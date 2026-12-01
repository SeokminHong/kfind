CREATE TABLE main.kfind_index_format(
    id INTEGER PRIMARY KEY CHECK(id = 1),
    version INTEGER NOT NULL
) STRICT;
CREATE TABLE main.kfind_documents(
    id INTEGER PRIMARY KEY,
    body TEXT NOT NULL
) STRICT;
CREATE VIEW main.kfind_index_content AS
    SELECT id, kfind_gram_terms(body) AS tokens FROM kfind_documents;
CREATE VIRTUAL TABLE main.kfind_grams USING fts5(
    tokens, content='kfind_index_content', content_rowid='id', tokenize='ascii', detail=none
);
CREATE TRIGGER main.kfind_documents_insert AFTER INSERT ON kfind_documents BEGIN
    INSERT INTO kfind_grams(rowid, tokens) VALUES(new.id, kfind_gram_terms(new.body));
END;
CREATE TRIGGER main.kfind_documents_update AFTER UPDATE OF id, body ON kfind_documents BEGIN
    INSERT INTO kfind_grams(kfind_grams, rowid, tokens) VALUES('delete', old.id, kfind_gram_terms(old.body));
    INSERT INTO kfind_grams(rowid, tokens) VALUES(new.id, kfind_gram_terms(new.body));
END;
CREATE TRIGGER main.kfind_documents_delete AFTER DELETE ON kfind_documents BEGIN
    INSERT INTO kfind_grams(kfind_grams, rowid, tokens) VALUES('delete', old.id, kfind_gram_terms(old.body));
END;
