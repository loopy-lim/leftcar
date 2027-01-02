export function frameLoop(draw: () => Promise<void>, fail: (error: unknown) => void) {
  let stopped = false;
  let request = 0;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let failures = 0;
  const tick = async () => {
    try {
      await draw();
      failures = 0;
      if (!stopped) request = requestAnimationFrame(tick);
    } catch (error) {
      if (stopped) return;
      if (failures >= 4) return fail(error);
      retry = setTimeout(tick, 100 * 2 ** failures++);
    }
  };
  void tick();
  return () => {
    stopped = true;
    clearTimeout(retry);
    cancelAnimationFrame(request);
  };
}
