import type { ReactNode } from "react";

/** A chat answer as small Markdown: "## Heading", "- item" lists, "| table |" rows and plain paragraphs. Never raw HTML. */
export default function ChatText({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  const lines = text.split("\n");
  let i = 0;
  const cells = (l: string) => l.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());
  while (i < lines.length) {
    const line = lines[i];
    if (line.trim().startsWith("|")) {
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        if (!/^\s*\|?[\s:|-]+\|?\s*$/.test(lines[i]) || !lines[i].includes("-")) rows.push(cells(lines[i]));
        i++;
      }
      const [head, ...body] = rows;
      blocks.push(
        <table key={blocks.length} className="chat-table">
          <thead>
            <tr>{head.map((c, k) => <th key={k}>{c}</th>)}</tr>
          </thead>
          <tbody>
            {body.map((r, k) => (
              <tr key={k}>{r.map((c, j) => <td key={j}>{c}</td>)}</tr>
            ))}
          </tbody>
        </table>,
      );
      continue;
    }
    if (line.startsWith("- ")) {
      const items: string[] = [];
      while (i < lines.length && lines[i].startsWith("- ")) items.push(lines[i++].slice(2));
      blocks.push(<ul key={blocks.length}>{items.map((t, k) => <li key={k}>{t}</li>)}</ul>);
      continue;
    }
    if (line.startsWith("## ")) blocks.push(<h4 key={blocks.length}>{line.slice(3)}</h4>);
    else if (line.trim()) blocks.push(<p key={blocks.length}>{line}</p>);
    i++;
  }
  return <div className="chat-text">{blocks}</div>;
}
