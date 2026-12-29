# Text formats and the command line

Everything in `@liulidesign/jinshu/schema` is a pure function, for a page, Logic, a server and a script alike.

| From and to | Functions |
| --- | --- |
| Markdown | `markdownToDocument(text)`, `markdownToBlocks(text)`, `documentToMarkdown(doc)` |
| Jinshu Markup, for a model: like HTML, with ids and nothing lost | `markupToBlocks(text)`, `documentToMarkup(doc)` |
| HTML, from a clipboard | `htmlToBlocks(html)` |
| Plain words | `plainText(block.runs)`, `documentTitle(doc)`, `extractOutline(doc)` |

```ts
// logic/convert.ts
import { applyOps, checkDocument, documentToMarkdown, markdownToDocument } from '@liulidesign/jinshu/schema';

/** The text with every "e-mail" as "email", or what is wrong with it. */
export function modern(text: string): string {
  const { doc, original } = markdownToDocument(text);
  const wrong = checkDocument(doc).filter(({ severity }) => severity === 'error');
  if (wrong.length > 0) return wrong.map(({ message }) => message).join('\n');
  const ops = doc.blocks.flatMap(block => ('runs' in block && block.runs?.some(run => 'text' in run && run.text.includes('e-mail')) ? [{ op: 'edit' as const, id: block.id, find: 'e-mail', replace: 'email', all: true as const }] : []));
  const edited = applyOps(doc, ops, { format: 'markdown' });
  return edited.status === 'refused' ? edited.problems.map(({ message }) => message).join('\n') : documentToMarkdown(edited.doc, { original }).text;
}
```

`markupToBlocks` and `markdownToDocument` report `problems` alongside their results.
`markdownToBlocks` and `htmlToBlocks` return arrays of blocks.

On export, `documentToMarkdown` reports what Markdown cannot hold. Pass the `original` from
`markdownToDocument` to preserve the bytes of unchanged blocks.

## The command line

The package ships a `jinshu` command for scripts and CI. The format follows the extension: `.md` Markdown, `.json` Jinshu
JSON, `.xml` Jinshu Markup.

```sh
npx @liulidesign/jinshu check lesson.md           # problems with code and id; exit 1 on an error
npx @liulidesign/jinshu check doc.json --profile markdown   # also what Markdown cannot hold
npx @liulidesign/jinshu outline lesson.md
npx @liulidesign/jinshu convert lesson.md -o lesson.json
npx @liulidesign/jinshu diff old.json new.json    # block by block, words included; exit 1 when they differ
npx @liulidesign/jinshu apply lesson.md ops.json --write    # all ops or none; `-` reads them from stdin
```

`jinshu convert` writes the format named by the output extension. Use `-o -` to print JSON.

`apply` takes a JSON array of [edits](format.md#edits), prints the result in the file's format, or writes it with `--write` or `-o <file>`; another
extension converts. A batch with an op that fails changes nothing and exits 1. In a Markdown file the blocks the ops did not touch
keep every byte. Every command takes `--json`; exit code 2 is a usage or I/O error. It needs Node 22.15 or later and no build step.
