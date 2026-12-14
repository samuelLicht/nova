import { describe, expect, it } from "vitest";
import { parseBlocks, parseInline } from "./markdown";

describe("parseBlocks", () => {
  it("separa párrafos, listas, títulos y código", () => {
    const blocks = parseBlocks(
      "## Plan\nPrimero esto.\nY esto.\n\n- uno\n- dos\n  sigue dos\n\n1. a\n2) b\n\n```rust\nfn main() {}\n```\nFin",
    );
    expect(blocks).toEqual([
      { type: "heading", text: "Plan" },
      { type: "p", text: "Primero esto.\nY esto." },
      { type: "list", ordered: false, items: ["uno", "dos sigue dos"] },
      { type: "list", ordered: true, items: ["a", "b"] },
      { type: "code", lang: "rust", text: "fn main() {}" },
      { type: "p", text: "Fin" },
    ]);
  });

  it("aguanta un bloque de código sin cerrar mientras llega el texto", () => {
    expect(parseBlocks("```\nlet x = 1;")).toEqual([{ type: "code", lang: "", text: "let x = 1;" }]);
  });

  it("no inventa bloques con texto vacío", () => {
    expect(parseBlocks("\n\n  \n")).toEqual([]);
  });
});

describe("parseInline", () => {
  it("reconoce negritas y código", () => {
    expect(parseInline("usa **Ctrl+C** y `pnpm dev` ya")).toEqual([
      { type: "text", text: "usa " },
      { type: "bold", text: "Ctrl+C" },
      { type: "text", text: " y " },
      { type: "code", text: "pnpm dev" },
      { type: "text", text: " ya" },
    ]);
  });

  it("deja el HTML como texto", () => {
    expect(parseInline("<img src=x onerror=alert(1)>")).toEqual([
      { type: "text", text: "<img src=x onerror=alert(1)>" },
    ]);
  });
});
