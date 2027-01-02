import { useEffect, useEffectEvent, useState, useSyncExternalStore, type FormEvent, type ReactNode } from "react";
import { Monitor, RotateCw, Settings2 } from "lucide-react";
import { getTranslation, type SupportedLanguage, type TranslationSchema } from "@leftcar/ui-tokens";
import { desktopCopy } from "./labels";
import { Button } from "../ui/primitives";
import { Text, View } from "react-native-web";
import { NativeAction } from "../ui/NativeAction";
import { body, muted, row } from "../ui/nativeStyles";
import { HubWindow, linkComputer } from "./hub";
import { UdpPortSettings } from "../ViewSettingsSection";
import { problem, type Computer, type UdpPorts } from "./protocol";

type Props = { model: HubWindow; t: TranslationSchema };
const titleRow = { ...row, justifyContent: "space-between" } as const;
const listStyle = { marginTop: 12, borderTopWidth: 1, borderColor: "var(--ui-outline)" };

function HubPrompt({ title, message, waiting, children }: {
  title: string | undefined;
  message: string;
  waiting?: boolean;
  children: ReactNode;
}) {
  return (
    <section className={waiting ? "v-approval" : "v-first"}>
      <View style={{ alignItems: "flex-start" }}>
        <Monitor size={waiting ? 32 : 39} strokeWidth={waiting ? 2 : 1.6} aria-hidden="true" />
        <Text {...{ role: "heading" }} aria-level={1} style={{ marginTop: 16, fontFamily: "inherit", color: "inherit", maxWidth: "100%" }}>{title}</Text>
        <Text {...{ role: waiting ? "status" : "paragraph" }} style={[muted, { marginTop: 8, marginBottom: 20 }]}>{message}</Text>
        {children}
      </View>
    </section>
  );
}
function Row({
  name,
  detail,
  action,
  onClick,
  disabled,
}: {
  name: string;
  detail: string;
  action: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <View {...{ role: "listitem" }} style={{ flexDirection: "row", alignItems: "center", gap: 12,
      paddingVertical: 12, borderBottomWidth: 1, borderColor: "var(--ui-outline)" }}>
      <Monitor size={20} color="var(--ui-muted-foreground)" style={{ flexShrink: 0 }} aria-hidden="true" />
      <View dataSet={{ identity: "computer" }} style={{ flex: 1, flexWrap: "wrap", columnGap: 10 }}>
        <Text style={[body, { fontWeight: "700", fontSize: 15, lineHeight: 22 }]}>{name}</Text>
        <Text style={[muted, { fontSize: 13 }]}>{detail}</Text>
      </View>
      <NativeAction secondary accessibilityLabel={`${action}: ${name}`} disabled={disabled} onPress={onClick} label={action} />
    </View>
  );
}
function computerKey(c: Computer) {
  return `${c.host}:${c.port}`;
}
function ComputerRows({
  computers,
  label,
  onSelect,
}: {
  computers: Computer[];
  label: string;
  onSelect: (c: Computer) => void;
}) {
  return (
    <View {...{ role: "list" }} style={listStyle}>
      {computers.map((c) => (
        <Row
          key={computerKey(c)}
          name={c.name}
          detail={[computerKey(c), ...(c.aliases ?? [])].join(" · ")}
          action={`→ ${label}`}
          onClick={() => onSelect(c)}
        />
      ))}
    </View>
  );
}
function Home({ model, t, language }: Props & { language: SupportedLanguage }) {
  const { loading, computers, error } = model.snapshot();
  if (loading) return <p role="status">{t.viewer.computersLoading}</p>;
  if (error)
    return (
      <>
        <h1>{t.viewer.computersTitle}</h1>
        <Button variant="secondary" onClick={() => void model.home()}>
          → {t.common.retry}
        </Button>
      </>
    );
  if (!computers.length)
    return (
      <HubPrompt title={t.viewer.emptyComputersTitle} message={desktopCopy[language].first}>
        <NativeAction onPress={() => void model.add()} label={`＋ ${t.viewer.addComputer}`} />
      </HubPrompt>
    );
  return (
    <>
      <View style={titleRow}>
        <h1>{t.viewer.computersTitle}</h1>
        <NativeAction secondary onPress={() => void model.add()} label={`＋ ${t.viewer.addComputer}`} />
      </View>
      <ComputerRows computers={computers} label={t.common.connect} onSelect={(c) => void model.catalog(c)} />
    </>
  );
}
type PortPanel = { ports?: UdpPorts; pending?: "load" | "save"; error?: string; attempted?: UdpPorts };
function HubPortSettings({ model, t }: Props) {
  const [panel, setPanel] = useState<PortPanel | null>(null);
  async function request(attempted?: UdpPorts) {
    if (panel?.pending) return;
    const ports = panel?.ports;
    setPanel({ ports, pending: attempted ? "save" : "load" });
    try {
      setPanel({ ports: await model.udpPorts(attempted) });
    } catch (cause) {
      setPanel({ ports, attempted, error: String(cause) });
    }
  }
  const refresh = useEffectEvent(() => {
    if (panel && !panel.attempted) void request();
  });
  useEffect(() => {
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  return (
    <div className="v-hub-udp">
      <Button size="compact" variant="ghost" aria-expanded={!!panel} disabled={!!panel?.pending} onClick={() => panel ? setPanel(null) : void request()}>
        <Settings2 size={15} aria-hidden="true" />{t.host.viewUdpPorts}
      </Button>
      {panel && <div className="rounded border border-outline">
        <UdpPortSettings key={panel.ports?.join(":") ?? "loading"} h={t.host} ports={panel.ports} disabled={!panel.ports || !!panel.pending || !!panel.error} save={request} />
        {panel.pending && <p role="status" className="px-4 pb-2">{panel.pending === "save" ? t.host.savingSettings : t.host.checkingSettings}</p>}
        {panel.error && <div className="space-y-1 px-4 pb-2">
          <p role="alert" className="v-error">{panel.attempted ? t.host.settingsSaveError : t.host.settingsLoadError} {panel.error}</p>
          <Button size="compact" variant="secondary" onClick={() => void request(panel.attempted)}><RotateCw size={14} aria-hidden="true" />{t.common.retry}</Button>
        </div>}
      </div>}
    </div>
  );
}

function Displays({ model, t, language }: Props & { language: SupportedLanguage }) {
  const { computer, displays, loading, opening, error } = model.snapshot();
  if (!computer) return null;
  return (
    <>
      <View style={{ marginBottom: 4 }}>
        <Text {...{ role: "paragraph" }} style={muted}>{computer.name}</Text>
      </View>
      <View style={titleRow}>
        <h1>{t.viewer.connectedHeroTitle}</h1>
        {displays.length > 1 && (
          <NativeAction secondary minHeight={44} disabled={opening} onPress={() => void model.open(displays)} label={`↗ ${t.desktopViewer.openAll}`} />
        )}
      </View>
      {loading ? (
        <p role="status">{t.desktopViewer.loading}</p>
      ) : displays.length ? (
        <View {...{ role: "list" }} style={listStyle}>
          {displays.map((display) => (
            <Row
              key={display.sourceId ?? display.index}
              name={display.name}
              detail={`${display.width} × ${display.height}`}
              action={`↗ ${t.common.open}`}
              disabled={opening}
              onClick={() => void model.open([display])}
            />
          ))}
        </View>
      ) : (
        !error && (
          <p role="status">
            {t.desktopViewer.noDisplays} {t.guest.grantPendingDesc}
          </p>
        )
      )}
      {!loading && !displays.length && (
        <Button variant="secondary" onClick={() => void model.refreshCatalog()}>
          ↻ {desktopCopy[language].check}
        </Button>
      )}
      <details className="v-forget">
        <summary>{t.viewer.btnClearToken}</summary>
        <p>{t.viewer.clearTokenAlertDesc}</p>
        <Button variant="secondary" onClick={() => void model.forget()}>
          {t.viewer.btnClearToken}
        </Button>
      </details>
    </>
  );
}
function PairForm({ model, t }: Props) {
  const { method, selected, pairError } = model.snapshot();
  const d = t.desktopViewer;
  const isLink = method === "link";
  const message =
    pairError === "rejected" ? d.rejected : pairError === "failed" ? d.pairFailed : problem(pairError, d);
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    const entry = (key: string) => String(data.get(key) ?? "").trim();
    if (isLink) {
      const payload = entry("link");
      void model.pair(linkComputer(payload), { kind: "link", payload });
    } else {
      const host = entry("host");
      const computer = method === "address" ? { host, port: Number(entry("port")), name: host } : selected;
      if (computer) void model.pair(computer, { kind: "code", code: entry("code") });
    }
  }
  return (
    <form className="v-form" onSubmit={submit}>
      {method === "address" && (
        <div className="v-address">
          <label>
            {d.host}
            <input
              name="host"
              placeholder="192.168.1.10"
              required
              pattern=".*\S.*"
              autoComplete="off"
              spellCheck={false}
            />
          </label>
          <label>
            {d.port}
            <input name="port" type="number" min="1" max="65535" defaultValue="7777" required />
          </label>
        </div>
      )}
      {method === "code" && <h2>{selected?.name}</h2>}
      {isLink ? (
        <label>
          {d.link}
          <input
            name="link"
            type="password"
            autoComplete="off"
            required
            aria-invalid={!!message}
            aria-describedby={message ? "pair-error" : undefined}
          />
        </label>
      ) : (
        <label>
          {d.code}
          <input
            name="code"
            inputMode="numeric"
            autoComplete="one-time-code"
            placeholder="000000"
            pattern="[0-9]{6}"
            maxLength={6}
            required
            aria-invalid={!!message}
            aria-describedby={message ? "pair-error" : undefined}
          />
        </label>
      )}
      {message && (
        <p className="v-error" id="pair-error" role="alert">
          {message}
        </p>
      )}
      <Button type="submit">→ {message ? t.common.retry : t.common.connect}</Button>
    </form>
  );
}
function Add({ model, t }: Props) {
  const { discovered, selected, loading, method, pending } = model.snapshot();
  const d = t.desktopViewer;
  return (
    <>
      {pending && (
        <HubPrompt waiting title={selected?.name} message={d.waitPair}>
          <NativeAction secondary minHeight={44} onPress={() => void model.cancel()} label={`× ${t.common.cancel}`} />
        </HubPrompt>
      )}
      <div hidden={pending}>
        <h1>{t.viewer.addComputer}</h1>
        <div className="v-add-layout">
          <section>
            <View style={titleRow}>
              <h2>{d.nearby}</h2>
              <Button variant="ghost" size="compact" disabled={loading} onClick={() => void model.discover()}>
                ↻ {t.common.refresh}
              </Button>
            </View>
            {discovered.length ? (
              <ComputerRows
                computers={discovered}
                label={t.common.connect}
                onSelect={(c) => model.select("code", c)}
              />
            ) : (
              <p role="status">{loading ? t.viewer.searching : d.noneNearby}</p>
            )}
          </section>
          <section className="v-join">
            <View style={row}>
              <Button
                size="compact"
                variant="secondary"
                aria-pressed={method === "address"}
                onClick={() => model.select("address")}
              >
                → {d.byAddress}
              </Button>
              <Button
                size="compact"
                variant="ghost"
                aria-pressed={method === "link"}
                onClick={() => model.select("link")}
              >
                ↗ {d.byLink}
              </Button>
            </View>
            {method !== "nearby" && (
              <PairForm
                key={method + (selected && method === "code" ? computerKey(selected) : "")}
                model={model}
                t={t}
              />
            )}
          </section>
        </div>
      </div>
    </>
  );
}
export function HubView({ model, language }: { model: HubWindow; language: SupportedLanguage }) {
  const t = getTranslation(language);
  const { error, page, pending } = useSyncExternalStore(model.subscribe, model.snapshot, model.snapshot);
  let content: ReactNode;
  if (page === "home") content = <Home model={model} t={t} language={language} />;
  else if (page === "add") content = <Add model={model} t={t} />;
  else content = <Displays model={model} t={t} language={language} />;
  return (
    <div className="v-hub">
      <header>
        <Monitor size={19} aria-hidden="true" />
        <strong>Leftcar</strong>
        <span>{t.desktopViewer.viewer}</span>
      </header>
      <main>
        {page !== "home" && !pending && (
          <button className="v-back" type="button" onClick={() => void model.home()}>
            ← {t.viewer.computersTitle}
          </button>
        )}
        {content}
        {page === "home" && <HubPortSettings model={model} t={t} />}
        {error && (
          <p role="alert" className="v-error">
            {error}
          </p>
        )}
      </main>
    </div>
  );
}
