// Markdown mínimo para las respuestas de NOVA: párrafos, listas, títulos,
// bloques de código, `código` y **negritas**. Se arma con elementos de React,
// nunca con HTML crudo, y los enlaces quedan como texto.

import type { ReactNode } from "react";

export type Block =
  | { type: "p"; text: string }
  | { type: "heading"; text: string }
  | { type: "code"; lang: string; text: string }
  | { type: "list"; ordered: boolean; items: string[] };

const BULLET = /^\s*[-*•]\s+(.*)$/;
const NUMBERED = /^\s*\d+[.)]\s+(.*)$/;
const HEADING = /^\s{0,3}#{1,6}\s+(.*)$/;

export function parseBlocks(source: string): Block[] {
  const lines = source.replace(/\r\n/g, "\n").split("\n");
  const at = (n: number): string => lines[n] ?? "";
  const blocks: Block[] = [];
  let paragraph: string[] = [];

  const flush = () => {
    if (paragraph.length) {
      blocks.push({ type: "p", text: paragraph.join("\n") });
      paragraph = [];
    }
  };

  for (let i = 0; i < lines.length; i++) {
    const line = at(i);
    const fence = line.match(/^\s*```\s*([\w+-]*)\s*$/);
    if (fence) {
      flush();
      const body: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```\s*$/.test(at(i))) {
        body.push(at(i));
        i++;
      }
      blocks.push({ type: "code", lang: fence[1] ?? "", text: body.join("\n") });
      continue;
    }
    if (!line.trim()) {
      flush();
      continue;
    }
    const heading = line.match(HEADING);
    if (heading) {
      flush();
      blocks.push({ type: "heading", text: (heading[1] ?? "").trim() });
      continue;
    }
    const bullet = line.match(BULLET);
    const numbered = bullet ? null : line.match(NUMBERED);
    if (bullet || numbered) {
      flush();
      const ordered = Boolean(numbered);
      const pattern = ordered ? NUMBERED : BULLET;
      const items: string[] = [];
      while (i < lines.length) {
        const current = at(i);
        const item = current.match(pattern);
        if (item) {
          items.push(item[1] ?? "");
        } else if (current.trim() && /^\s{2,}/.test(current) && items.length) {
          items[items.length - 1] += ` ${current.trim()}`;
        } else {
          break;
        }
        i++;
      }
      i--;
      blocks.push({ type: "list", ordered, items });
      continue;
    }
    paragraph.push(line);
  }
  flush();
  return blocks;
}

export type Inline = { type: "text" | "bold" | "code"; text: string };

export function parseInline(text: string): Inline[] {
  const parts: Inline[] = [];
  const pattern = /(`[^`\n]+`|\*\*[^*\n]+\*\*)/g;
  let last = 0;
  for (const match of text.matchAll(pattern)) {
    const index = match.index ?? 0;
    if (index > last) parts.push({ type: "text", text: text.slice(last, index) });
    const token = match[0];
    parts.push(
      token.startsWith("`")
        ? { type: "code", text: token.slice(1, -1) }
        : { type: "bold", text: token.slice(2, -2) },
    );
    last = index + token.length;
  }
  if (last < text.length) parts.push({ type: "text", text: text.slice(last) });
  return parts;
}

function renderInline(text: string): ReactNode[] {
  return parseInline(text).map((part, i) => {
    switch (part.type) {
      case "bold":
        return (
          <strong key={i} className="font-semibold text-fg">
            {part.text}
          </strong>
        );
      case "code":
        return (
          <code key={i} className="rounded bg-raised px-1.5 py-0.5 font-mono text-[0.85em] text-accent-text">
            {part.text}
          </code>
        );
      default:
        return <span key={i}>{part.text}</span>;
    }
  });
}

export function Markdown({ source }: { source: string }) {
  return (
    <div className="space-y-3 leading-relaxed select-text">
      {parseBlocks(source).map((block, i) => {
        switch (block.type) {
          case "heading":
            return (
              <p key={i} className="font-display font-semibold text-fg">
                {renderInline(block.text)}
              </p>
            );
          case "code":
            return (
              <pre
                key={i}
                className="overflow-x-auto rounded-xl border border-line bg-ink px-4 py-3 font-mono text-[13px] leading-snug text-fg-2"
              >
                <code>{block.text}</code>
              </pre>
            );
          case "list": {
            const Tag = block.ordered ? "ol" : "ul";
            return (
              <Tag key={i} className={`space-y-1 pl-5 ${block.ordered ? "list-decimal" : "list-disc"} marker:text-fg-3`}>
                {block.items.map((item, j) => (
                  <li key={j}>{renderInline(item)}</li>
                ))}
              </Tag>
            );
          }
          default:
            return (
              <p key={i} className="whitespace-pre-wrap">
                {renderInline(block.text)}
              </p>
            );
        }
      })}
    </div>
  );
}
