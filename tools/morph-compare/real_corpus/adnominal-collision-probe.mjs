import { readFileSync } from 'node:fs'

for (const path of process.argv.slice(2)) {
  let sentId
  for (const line of readFileSync(path, 'utf8').split('\n')) {
    if (line.startsWith('# sent_id = ')) {
      sentId = line.slice(12)
    }
    if (!line.startsWith('# text = ')) continue
    const text = line.slice(9)
    if (!/[가-힣]+[러려마]운|(?<![가-힣])운(?![가-힣])/u.test(text)) continue
    // The runner requires this field. Review the changed spans and whole words
    // separately; the selected sentences can also contain genuine verb matches.
    console.log(JSON.stringify({
      id: `${path.split('/').at(-1)}:${sentId}`,
      query: '울다',
      pos: 'verb',
      text,
      expected: false,
    }))
  }
}
