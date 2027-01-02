import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { frameLoop } from "./frameLoop";

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("requestAnimationFrame", vi.fn(() => 17));
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("resumes drawing after a transient frame error and stops on unmount", async () => {
  const draw = vi.fn().mockRejectedValueOnce(Error("temporary")).mockResolvedValue(undefined);
  const fail = vi.fn();
  const stop = frameLoop(draw, fail);
  await vi.advanceTimersByTimeAsync(100);
  expect(draw).toHaveBeenCalledTimes(2);
  expect(requestAnimationFrame).toHaveBeenCalledOnce();
  expect(fail).not.toHaveBeenCalled();
  stop();
  expect(cancelAnimationFrame).toHaveBeenCalledWith(17);
});

it("exposes recovery after four retries and cancels pending backoff", async () => {
  const draw = vi.fn().mockRejectedValue(Error("offline"));
  const fail = vi.fn();
  const stop = frameLoop(draw, fail);
  await vi.advanceTimersByTimeAsync(1500);
  expect(draw).toHaveBeenCalledTimes(5);
  expect(fail).toHaveBeenCalledOnce();
  stop();
  const cancel = frameLoop(draw, fail);
  await vi.advanceTimersByTimeAsync(50);
  cancel();
  await vi.runAllTimersAsync();
  expect(draw).toHaveBeenCalledTimes(6);
  expect(fail).toHaveBeenCalledOnce();
});
