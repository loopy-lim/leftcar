import { Observable, type Api, type Computer, type Display, type Pair, type UdpPorts, validUdpPorts } from "./protocol";

import { nearbyComputer, pairingDigits } from "../lib/desktopControl";

type Hub = {
  page: "home" | "add" | "displays";
  computers: Computer[];
  discovered: Computer[];
  computer?: Computer;
  displays: Display[];
  loading: boolean;
  opening: boolean;
  pending: boolean;
  error: string;
  pairError: string;
  selected?: Computer;
  method: "nearby" | "address" | "code" | "link";
};
type Method = { kind: "code"; code: string } | { kind: "link"; payload: string };
export function linkComputer(payload: string): Computer | null {
  try {
    const { h, p } = JSON.parse(payload);
    if (typeof h === "string" && h.trim() && Number.isInteger(p) && p > 0 && p <= 65535)
      return { name: h, host: h, port: p };
  } catch {
    return null;
  }
  return null;
}

export class HubWindow extends Observable<Hub> {
  private pageId = 0;
  private attempt = 0;
  private fps = 60;
  constructor(private readonly api: Api) {
    super({
      page: "home",
      computers: [],
      discovered: [],
      displays: [],
      loading: true,
      opening: false,
      pending: false,
      error: "",
      pairError: "",
      method: "nearby",
    });
  }
  async udpPorts(next?: UdpPorts) {
    if (next && !validUdpPorts(next)) throw Error("Invalid UDP port range");
    const ports = next
      ? await this.api<UdpPorts>("viewer_set_udp_ports", { udpPorts: next })
      : await this.api<UdpPorts>("viewer_udp_ports");
    if (!validUdpPorts(ports)) throw Error("Invalid UDP port range");
    return ports;
  }
  initialize(maxFps: number) {
    this.fps = maxFps;
    return this.home();
  }
  readonly fail = (error: unknown) => this.update({ error: String(error), loading: false });
  private refreshTimer?: ReturnType<typeof setTimeout>;
  private nextPage() {
    clearTimeout(this.refreshTimer);
    return ++this.pageId;
  }
  dispose() {
    ++this.attempt;
    this.nextPage();
  }
  async home() {
    const page = this.nextPage();
    this.update({ page: "home", loading: true, pending: false, error: "", pairError: "", opening: false });
    try {
      const { computers } = await this.api<{ computers: Computer[] }>("viewer_computers");
      if (this.pageId === page) this.update({ computers, loading: false });
    } catch (error) {
      if (page === this.pageId) this.fail(error);
    }
  }
  add() {
    this.update({
      page: "add",
      method: "nearby",
      selected: undefined,
      discovered: [],
      pairError: "",
      error: "",
    });
    return this.discover();
  }
  async discover() {
    const page = this.nextPage();
    this.update({ loading: true, error: "" });
    try {
      const { discovered } = await this.api<{ discovered: Computer[] }>("viewer_discover");
      if (this.pageId !== page) return;
      const nearby = await Promise.all(discovered.map(nearbyComputer));
      if (this.pageId === page) this.update({ discovered: discovered.filter((_, index) => nearby[index]), loading: false });
    } catch (error) {
      if (page === this.pageId) this.fail(error);
    }
  }
  select(method: Hub["method"], selected?: Computer) {
    this.update({ method, selected, pairError: "" });
  }
  async catalog(computer: Computer) {
    this.nextPage();
    this.update({
      page: "displays",
      computer,
      displays: [],
      loading: true,
      pending: false,
      opening: false,
      error: "",
    });
    await this.refreshCatalog();
  }
  private reading?: number;
  async refreshCatalog() {
    const { computer } = this.value;
    const page = this.pageId;
    if (this.value.page !== "displays" || !computer || this.reading === page) return;
    clearTimeout(this.refreshTimer);
    this.reading = page;
    try {
      const { displays } = await this.api<{ displays: Display[] }>("viewer_catalog", { computer });
      if (page !== this.pageId) return;
      this.update({ displays, loading: false, error: "" });
      if (!displays.length) this.refreshTimer = setTimeout(() => void this.refreshCatalog(), 2000);
    } catch (error) {
      if (page === this.pageId) this.fail(error);
    } finally {
      if (this.reading === page) this.reading = undefined;
    }
  }
  async open(displays: Display[]) {
    if (this.value.opening) return;
    const { computer } = this.value;
    const page = this.pageId;
    this.update({ opening: true, error: "" });
    try {
      const results = await Promise.allSettled(
        displays.map((display) => this.api("viewer_open_display", { computer, display, fps: this.fps })),
      );
      const failure = results.find((result) => result.status === "rejected");
      if (failure?.status === "rejected" && page === this.pageId) this.fail(failure.reason);
    } catch (error) {
      if (page === this.pageId) this.fail(error);
    } finally {
      if (page === this.pageId) this.update({ opening: false });
    }
  }
  async forget() {
    const { computer } = this.value;
    try {
      await this.api("viewer_forget_computer", { computer });
      if (computer === this.value.computer && this.value.page === "displays") await this.home();
    } catch (error) {
      this.fail(error);
    }
  }
  async pair(computer: Computer | null, method: Method) {
    if (!computer) {
      this.update({ pairError: "invalid pairing QR payload" });
      return;
    }
    if (this.value.pending) return;
    const attempt = ++this.attempt;
    this.update({ pending: true, selected: computer, pairError: "" });
    try {
      const verified = method.kind === "code" ? { ...method, code: await pairingDigits(method.code) } : method;
      if (attempt !== this.attempt) return;
      const result = await this.api<Pair>("viewer_pair", { computer, method: verified, deviceName: "Leftcar Desktop" });
      if (attempt === this.attempt) this.pairResult(result);
    } catch (error) {
      if (attempt === this.attempt) this.pairResult({ state: "failed", message: String(error) });
    }
  }
  pairResult(result: Pair) {
    if (
      result.state === "paired" &&
      result.computer &&
      this.value.page === "displays" &&
      result.computer.host === this.value.computer?.host &&
      result.computer.port === this.value.computer.port
    ) {
      void this.refreshCatalog();
      return;
    }
    if (!this.value.pending || this.value.page !== "add" || result.state === "pending") return;
    ++this.attempt;
    const computer = result.computer || this.value.selected;
    this.update({ pending: false });
    if (result.state === "paired" && computer) void this.catalog(computer);
    else this.update({ pairError: result.message === "cancelled" ? "" : result.message || result.state });
  }
  async cancel() {
    const attempt = this.attempt;
    try {
      await this.api("viewer_cancel_pair");
      if (attempt === this.attempt) {
        ++this.attempt;
        this.update({ pending: false, pairError: "" });
      }
    } catch (error) {
      this.fail(error);
    }
  }
}
