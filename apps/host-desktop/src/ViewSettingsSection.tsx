import { useEffect, useState, useSyncExternalStore } from "react";
import { Check, Globe, RotateCw } from "lucide-react";
import { portRange, validUdpPorts, type UdpPorts } from "./viewer/protocol";
import { interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Notice, Surface, Text, Toggle } from "./ui/primitives";
import { createViewSettingsStore } from "./viewSettings";

export function UdpPortSettings({ h, ports, disabled, save }: {
  h: TranslationSchema["host"]; ports?: UdpPorts; disabled: boolean; save: (ports: UdpPorts) => void;
}) {
  const [draft, setDraft] = useState(() => ports?.map(String) ?? ["", ""]);
  const range = draft.map((value) => /^\d+$/.test(value) ? Number(value) : NaN);
  const valid = validUdpPorts(range);
  const dirty = !!ports && range.some((value, index) => value !== ports[index]);
  return (
    <fieldset className="min-w-0 space-y-2 px-4 py-2" disabled={disabled}>
      <legend className="float-left w-full font-semibold">{h.viewUdpPorts}</legend>
      {ports && <p className="clear-both text-caption text-muted-foreground">{interpolate(h.viewUdpCurrent, { range: portRange(ports) })}</p>}
      <div className="clear-both flex flex-wrap items-end gap-2">
        {[h.viewUdpFirst, h.viewUdpLast].map((label, index) => (
          <label key={label} className="grid gap-1 text-caption">{label}
            <input className="min-h-11 w-24 rounded border border-outline bg-transparent px-2 py-1 text-body" type="number" min={1024} max={65535} step={1} value={draft[index]}
              aria-invalid={dirty && !valid} aria-describedby={dirty && !valid ? "udp-range-error" : undefined}
              onChange={(event) => setDraft(draft.map((value, i) => i === index ? event.target.value : value))} />
          </label>
        ))}
        <Button size="compact" variant="secondary" disabled={disabled || !dirty || !valid} onClick={() => valid && save(range)}><Check size={14} aria-hidden="true" />{h.viewUdpSave}</Button>
      </div>
      {dirty && !valid && <p role="status" id="udp-range-error" className="text-caption text-danger">{h.viewUdpInvalid}</p>}
    </fieldset>
  );
}

export function ViewSettingsSection({ t, onToggleLanguage }: { t: TranslationSchema; onToggleLanguage: () => void }) {
  const [store] = useState(createViewSettingsStore);
  const { settings, pending, failure } = useSyncExternalStore(store.subscribe, store.snapshot, store.snapshot);
  useEffect(() => {
    void store.load();
    const refresh = () => { void store.refresh(); };
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [store]);
  const disabled = !settings || !!pending || !!failure;
  const h = t.host;
  const scaleChoices = [
    { value: "fit", label: h.viewFit, hint: h.viewFitHint },
    { value: "native", label: h.viewNative, hint: h.viewNativeHint },
  ] as const;
  return (
    <section className="space-y-2" aria-label={h.viewSection}>
      <h3 className="text-caption text-muted-foreground font-semibold">{h.viewSection}</h3>
      <Surface variant="card" className="divide-y divide-outline p-0">
        <div className="flex flex-col items-start gap-2 px-4 py-2 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0 flex-1">
            <Text className="block font-semibold">{t.common.languageTitle}</Text>
            <p className="text-caption text-muted-foreground">{h.viewLanguageHint}</p>
          </div>
          <Button variant="secondary" size="compact" onClick={onToggleLanguage}>
            <Globe size={16} aria-hidden="true" />{t.common.toggleLanguage}
          </Button>
        </div>
        <div className="flex items-center justify-between gap-3 px-4 py-1">
          <Text className="font-semibold">{h.viewDiagnostics}</Text>
          <Toggle aria-label={h.viewDiagnostics} checked={settings?.diagnosticsDefault ?? false} disabled={disabled} onClick={store.toggleDiagnostics} />
        </div>
        <div className="space-y-1 px-4 py-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <Text className="font-semibold">{h.viewScale}</Text>
            <div role="group" aria-label={h.viewScale} className="flex rounded-lg border border-outline p-0.5">
              {scaleChoices.map(({ value, label, hint }) => (
                <Button key={value} variant={settings?.scale === value ? "secondary" : "ghost"} size="compact" aria-pressed={settings?.scale === value} title={hint} disabled={disabled} onClick={() => store.selectScale(value)}>
                  {label}
                </Button>
              ))}
            </div>
          </div>
          <p className="text-caption text-muted-foreground">{scaleChoices.find(({ value }) => value === settings?.scale)?.hint}</p>
        </div>
        <UdpPortSettings key={settings?.udpPorts?.join(":") ?? "loading"} h={h} ports={settings?.udpPorts} disabled={disabled} save={store.saveUdpPorts} />
        <div className="space-y-1 px-4 py-2">
          <Text className="font-semibold">{h.viewShortcuts}</Text>
          <dl className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-3 gap-y-1 text-caption">
            <dt><kbd>F11</kbd></dt><dd>{h.viewFullscreen}</dd>
            <dt>{h.viewDoubleClick}</dt><dd>{h.viewFullscreen}</dd>
            <dt><kbd>Esc</kbd></dt><dd>{h.viewReleaseKeyboard}</dd>
          </dl>
          <p className="pt-1 text-caption text-muted-foreground">{h.viewWindowDefaults}</p>
        </div>
      </Surface>
      {pending && <Text variant="caption" tone="muted" role="status">{pending === "save" ? h.savingSettings : h.checkingSettings}</Text>}
      {failure && (
        <Notice tone="error" className="space-y-1">
          <p>{{ load: h.settingsLoadError, save: h.settingsSaveError }[failure.action.type]}</p>
          <p className="text-caption">{failure.detail}</p>
          <Button size="compact" variant="secondary" onClick={store.retry}><RotateCw size={14} aria-hidden="true" />{t.common.retry}</Button>
        </Notice>
      )}
    </section>
  );
}
