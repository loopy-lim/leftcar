import { describe, expect, it } from "vitest";
import app from "./index";

const retiredRoutes = [
  ["POST", "/v1/auth/register"],
  ["POST", "/v1/auth/login"],
  ["POST", "/v1/auth/logout"],
  ["GET", "/v1/me"],
  ["POST", "/v1/enroll"],
  ["DELETE", "/v1/me/hosts/AB2DEFGH"],
] as const;

describe("accountless relay", () => {
  it.each(retiredRoutes)("does not serve %s %s", async (method, path) => {
    const response = await app.request(path, { method });
    expect(response.status).toBe(404);
    await expect(response.json()).resolves.toEqual({ error: "not_found" });
  });

  it("keeps the health route available", async () => {
    const response = await app.request("/healthz");
    expect(response.status).toBe(200);
    await expect(response.json()).resolves.toEqual({ ok: true });
  });
});
