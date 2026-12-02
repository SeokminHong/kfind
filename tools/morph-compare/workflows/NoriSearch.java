import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashMap;
import java.util.List;
import java.util.TreeSet;

import org.apache.lucene.analysis.ko.KoreanAnalyzer;
import org.apache.lucene.analysis.tokenattributes.CharTermAttribute;
import org.apache.lucene.document.Document;
import org.apache.lucene.document.Field;
import org.apache.lucene.document.FieldType;
import org.apache.lucene.document.StringField;
import org.apache.lucene.index.DirectoryReader;
import org.apache.lucene.index.IndexOptions;
import org.apache.lucene.index.IndexWriter;
import org.apache.lucene.index.IndexWriterConfig;
import org.apache.lucene.index.MultiTerms;
import org.apache.lucene.index.PostingsEnum;
import org.apache.lucene.index.Term;
import org.apache.lucene.search.IndexSearcher;
import org.apache.lucene.search.TermQuery;
import org.apache.lucene.store.FSDirectory;
import org.apache.lucene.util.BytesRef;
import org.apache.lucene.util.Version;

public final class NoriSearch {
    private static final String FIELD = "body";

    record Query(int document, String text) {}
    record Hit(int document, int start, int end) implements Comparable<Hit> {
        public int compareTo(Hit other) {
            int docOrder = Integer.compare(document, other.document);
            if (docOrder != 0) return docOrder;
            int startOrder = Integer.compare(start, other.start);
            return startOrder == 0 ? Integer.compare(end, other.end) : startOrder;
        }
    }

    private static String decode(String line) {
        return new String(Base64.getDecoder().decode(line), StandardCharsets.UTF_8);
    }

    private static List<BytesRef> terms(KoreanAnalyzer analyzer, String text) throws Exception {
        try (var stream = analyzer.tokenStream(FIELD, text)) {
            var token = stream.addAttribute(CharTermAttribute.class);
            var terms = new ArrayList<BytesRef>();
            stream.reset();
            while (stream.incrementToken()) terms.add(new BytesRef(token.toString()));
            stream.end();
            return terms;
        }
    }

    private static TreeSet<Hit> search(DirectoryReader reader, List<BytesRef> terms, int document)
        throws Exception {
        var found = new TreeSet<Hit>();
        for (var term : terms) {
            var postings = MultiTerms.getTermPostingsEnum(reader, FIELD, term, PostingsEnum.OFFSETS);
            if (postings == null) continue;
            if (document >= 0) {
                if (postings.advance(document) == document) addHits(postings, found);
            } else {
                while (postings.nextDoc() != PostingsEnum.NO_MORE_DOCS) addHits(postings, found);
            }
        }
        return found;
    }

    private static void addHits(PostingsEnum postings, TreeSet<Hit> found) throws Exception {
        for (int index = 0, count = postings.freq(); index < count; index++) {
            postings.nextPosition();
            found.add(new Hit(postings.docID(), postings.startOffset(), postings.endOffset()));
        }
    }

    private static int[] byteOffsets(String body) {
        var offsets = new int[body.length() + 1];
        int bytes = 0;
        for (int index = 0; index < body.length();) {
            int cp = body.codePointAt(index);
            bytes += cp <= 0x7f ? 1 : cp <= 0x7ff ? 2 : cp <= 0xffff ? 3 : 4;
            index += Character.charCount(cp);
            offsets[index] = bytes;
        }
        return offsets;
    }

    private static Document document(int id, String body, FieldType type) {
        var doc = new Document();
        doc.add(new StringField("key", Integer.toString(id), Field.Store.NO));
        doc.add(new Field(FIELD, body, type));
        return doc;
    }

    private static int occurrences(FSDirectory directory, String term) throws Exception {
        try (var reader = DirectoryReader.open(directory)) {
            return new IndexSearcher(reader).count(new TermQuery(new Term(FIELD, term)));
        }
    }

    private static String updates(FSDirectory directory, KoreanAnalyzer analyzer,
                                  FieldType type, int firstId) throws Exception {
        String before = "도서관";
        String after = "축구장";
        String beforeTerm = terms(analyzer, before).getFirst().utf8ToString();
        String afterTerm = terms(analyzer, after).getFirst().utf8ToString();
        int initialBefore = occurrences(directory, beforeTerm);
        int initialAfter = occurrences(directory, afterTerm);
        try (var writer = new IndexWriter(directory, new IndexWriterConfig(analyzer)
            .setOpenMode(IndexWriterConfig.OpenMode.APPEND))) {
            long started = System.nanoTime();
            writer.addDocument(document(firstId, before, type));
            writer.commit();
            long insert = System.nanoTime() - started;
            if (occurrences(directory, beforeTerm) != initialBefore + 1) throw new IllegalStateException("insert");
            var key = new Term("key", Integer.toString(firstId));
            started = System.nanoTime();
            writer.updateDocument(key, document(firstId, after, type));
            writer.commit();
            long update = System.nanoTime() - started;
            if (occurrences(directory, beforeTerm) != initialBefore || occurrences(directory, afterTerm) != initialAfter + 1) {
                throw new IllegalStateException("update");
            }
            started = System.nanoTime();
            writer.deleteDocuments(key);
            writer.commit();
            long delete = System.nanoTime() - started;
            if (occurrences(directory, afterTerm) != initialAfter) throw new IllegalStateException("delete");
            started = System.nanoTime();
            for (int offset = 0; offset < 100; offset++) writer.addDocument(document(firstId + offset, before, type));
            writer.commit();
            long batch = System.nanoTime() - started;
            if (occurrences(directory, beforeTerm) != initialBefore + 100) throw new IllegalStateException("batch");
            return """
                {"insert":%d,"update":%d,"delete":%d,"batch_insert_100":%d}""".formatted(
                insert, update, delete, batch);
        }
    }

    private static void evaluate(KoreanAnalyzer analyzer, DirectoryReader reader, List<String> bodies,
                                 List<Query> queries, int[] schedule, StringBuilder output) throws Exception {
        var prepared = new HashMap<Integer, List<BytesRef>>();
        var offsets = new HashMap<Integer, int[]>();
        for (int sample = 0; sample < schedule.length; sample++) {
            int index = schedule[sample];
            var query = queries.get(index);
            long start = System.nanoTime();
            var terms = prepared.get(index);
            boolean first = terms == null;
            if (first) {
                terms = terms(analyzer, query.text());
                prepared.put(index, terms);
            }
            long compiled = System.nanoTime();
            var hits = search(reader, terms, query.document());
            long searched = System.nanoTime();
            var spans = new StringBuilder("[");
            int previous = -1;
            int candidates = 0;
            for (var hit : hits) {
                if (hit.document() != previous) {
                    previous = hit.document();
                    candidates++;
                }
                int[] bytes = offsets.computeIfAbsent(hit.document(), doc -> byteOffsets(bodies.get(doc)));
                if (spans.length() > 1) spans.append(',');
                spans.append('[').append(hit.document()).append(',').append(bytes[hit.start()])
                    .append(',').append(bytes[hit.end()]).append(']');
            }
            long finished = System.nanoTime();
            if (sample != 0) output.append(',');
            output.append(("""
                {"query":%d,"compile_ns":%s,"search_ns":%d,"result_ns":%d,"total_ns":%d,
                 "candidate_documents":%d,"hits":%s}
                """).formatted(index, first ? Long.toString(compiled - start) : "null",
                searched - compiled, finished - searched, finished - start, candidates,
                first ? spans.append(']').toString() : "null"));
        }
    }

    public static void main(String[] args) throws Exception {
        long started = System.nanoTime();
        var input = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        int count = Integer.parseInt(input.readLine());
        var bodies = new ArrayList<String>(count);
        for (int index = 0; index < count; index++) bodies.add(decode(input.readLine()));
        count = Integer.parseInt(input.readLine());
        var queries = new ArrayList<Query>(count);
        for (int index = 0; index < count; index++) {
            var columns = input.readLine().split("\t", 2);
            queries.add(new Query(Integer.parseInt(columns[0]), decode(columns[1])));
        }
        var schedule = java.util.Arrays.stream(input.readLine().split(",")).mapToInt(Integer::parseInt).toArray();
        long inputNanos = System.nanoTime() - started;
        started = System.nanoTime();
        var indexPath = Files.createTempDirectory("kfind-nori-");
        try (var analyzer = new KoreanAnalyzer(); var directory = FSDirectory.open(indexPath)) {
            long initialization = System.nanoTime() - started;
            var type = new FieldType();
            type.setTokenized(true);
            type.setIndexOptions(IndexOptions.DOCS_AND_FREQS_AND_POSITIONS_AND_OFFSETS);
            type.freeze();
            started = System.nanoTime();
            long commitNanos;
            long insertNanos;
            try (var writer = new IndexWriter(directory, new IndexWriterConfig(analyzer))) {
                for (int id = 0; id < bodies.size(); id++) writer.addDocument(document(id, bodies.get(id), type));
                insertNanos = System.nanoTime() - started;
                started = System.nanoTime();
                writer.commit();
                commitNanos = System.nanoTime() - started;
            }
            var output = new StringBuilder();
            started = System.nanoTime();
            try (var reader = DirectoryReader.open(directory)) {
                long openNanos = System.nanoTime() - started;
                long size = 0;
                for (var name : directory.listAll()) size += directory.fileLength(name);
                output.append(("""
                    {"version":"%s","index_bytes":%d,"stages_ns":{"input":%d,"initialization":%d,
                     "index_insert":%d,"index_commit":%d,"index_open_reader":%d},"samples":[
                    """).formatted(Version.LATEST, size, inputNanos, initialization,
                    insertNanos, commitNanos, openNanos));
                evaluate(analyzer, reader, bodies, queries, schedule, output);
            }
            System.out.println(output.append("],\"updates_ns\":")
                .append(updates(directory, analyzer, type, bodies.size())).append('}'));
        } finally {
            try (var files = Files.list(indexPath)) {
                for (var file : files.toList()) Files.delete(file);
            }
            Files.delete(indexPath);
        }
    }
}
