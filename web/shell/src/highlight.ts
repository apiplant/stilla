// Light syntax highlighting for code previews: comments, strings, numbers
// and keywords, by file extension. Output is escaped HTML with <span>s.

const KEYWORDS = new Set(
  (
    "as async await break case catch class const continue crate def default defer del do elif else enum except export extends " +
    "false finally fn for from func function go if impl import in interface is lambda let loop match mod module mut new nil " +
    "none null package pass pub raise return self static struct super switch this throw trait true try type typeof union " +
    "unsafe use var void where while with yield"
  ).split(" "),
);

const LINE_COMMENT: Record<string, string> = {
  py: "#", sh: "#", bash: "#", rb: "#", toml: "#", yaml: "#", yml: "#", kanban: "#", sproj: "#",
  sql: "--", lua: "--", hs: "--",
};

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

export function highlight(code: string, ext: string): string {
  if (code.length > 400_000) return escape(code);
  const line = LINE_COMMENT[ext] ?? "//";
  const block = !LINE_COMMENT[ext] || ext === "sql";
  let out = "";
  let i = 0;
  const n = code.length;
  const span = (cls: string, text: string) => `<span class="hl-${cls}">${escape(text)}</span>`;
  while (i < n) {
    const c = code[i]!;
    if (code.startsWith(line, i)) {
      const end = code.indexOf("\n", i);
      const stop = end < 0 ? n : end;
      out += span("comment", code.slice(i, stop));
      i = stop;
    } else if (block && code.startsWith("/*", i)) {
      const end = code.indexOf("*/", i + 2);
      const stop = end < 0 ? n : end + 2;
      out += span("comment", code.slice(i, stop));
      i = stop;
    } else if (c === '"' || c === "'" || c === "`") {
      let j = i + 1;
      while (j < n && code[j] !== c && !(code[j] === "\n" && c !== "`")) j += code[j] === "\\" ? 2 : 1;
      out += span("string", code.slice(i, Math.min(j + 1, n)));
      i = j + 1;
    } else if (/[0-9]/.test(c) && !/[\w]/.test(code[i - 1] ?? "")) {
      const m = /^[0-9][0-9_a-fA-FxXoObB.]*/.exec(code.slice(i, i + 40))!;
      out += span("number", m[0]);
      i += m[0].length;
    } else if (/[A-Za-z_]/.test(c)) {
      const m = /^[A-Za-z_][\w]*/.exec(code.slice(i, i + 80))!;
      const word = m[0];
      out += KEYWORDS.has(word) ? span("keyword", word) : /^[A-Z]/.test(word) ? span("type", word) : escape(word);
      i += word.length;
    } else {
      out += escape(c);
      i++;
    }
  }
  return out;
}
