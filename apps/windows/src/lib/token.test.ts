import { describe, expect, it } from "vitest";
import { cleanToken, tokenProblem } from "./token";

describe("tokenProblem", () => {
  it("accepts setup tokens and API keys, pasted whitespace included", () => {
    expect(tokenProblem("sk-ant-oat01-Ab_9-xyzAA")).toBeNull();
    expect(tokenProblem(" sk-ant-api03-Ab_9-xyzAA\n")).toBeNull();
    expect(tokenProblem("")).toBeNull();
  });

  it("names the sign-in code from the browser", () => {
    expect(tokenProblem("T6N70lLeqacj0Xabc#state123")).toMatch(/sign-in code/);
  });

  it("rejects other shapes", () => {
    for (const bad of ["T6N70lLeqacj0X", "sk-ant-oat01-é", "oat01-abc"]) {
      expect(tokenProblem(bad), bad).toMatch(/^Not a setup token/);
    }
  });

  it("drops whitespace before sending", () => {
    expect(cleanToken(" sk-ant-oat01-a\nb ")).toBe("sk-ant-oat01-ab");
  });
});
