import { describe, expect, it } from "vitest";
import { createToggleGate } from "./toggleGate";

describe("toggle gate", () => {
  it("ignores responses from superseded requests", () => {
    const gate = createToggleGate();
    const first = gate.issue();
    expect(gate.isCurrent(first)).toBe(true);

    const second = gate.issue();
    expect(gate.isCurrent(first)).toBe(false);
    expect(gate.isCurrent(second)).toBe(true);
  });

  it("ignores initial-load responses once a toggle was issued", () => {
    const gate = createToggleGate();
    expect(gate.allowsInitialLoad()).toBe(true);

    gate.issue();
    expect(gate.allowsInitialLoad()).toBe(false);
  });
});
