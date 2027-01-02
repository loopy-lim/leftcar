import { useCallback, useEffect, useRef, useState } from "react";
import { StyleSheet, Text, TextInput, View } from "react-native";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import type {
  HostDesktopBridge,
  HostSourceView,
  ProbeResultView,
  SavedComputerView,
  ViewerCatalogResult,
} from "./bridge";
import { ActionButton, Badge, Card, FitText, InlineNotice } from "./primitives";
import { desktopMetrics, type DesktopPalette } from "./theme";

function computerId(computer: SavedComputerView): string {
  return `${computer.host}:${computer.port}`;
}

function withoutKey<T>(record: Record<string, T>, key: string): Record<string, T> {
  return Object.fromEntries(Object.entries(record).filter(([name]) => name !== key));
}

function scanButtonLabel(scanning: boolean, language: SupportedLanguage): string {
  if (scanning) return language === "ko" ? "찾는 중…" : "Scanning…";
  return language === "ko" ? "주변 찾기" : "Scan nearby";
}

function scanEmptyCopy(scanning: boolean, language: SupportedLanguage): string {
  if (scanning) {
    return language === "ko"
      ? "같은 Wi-Fi 또는 LAN의 Leftcar 호스트를 찾고 있습니다…"
      : "Searching for Leftcar hosts on the local network…";
  }
  return language === "ko"
    ? "주변 찾기를 눌러 같은 네트워크에서 실행 중인 Leftcar 호스트를 찾을 수 있습니다."
    : "Scan to discover Leftcar hosts running on your local network.";
}

function AddComputerCard({
  language,
  t,
  palette,
  saving,
  primaryAction,
  formError,
  onClearError,
  onSubmit,
}: {
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  saving: boolean;
  primaryAction: boolean;
  formError: string | null;
  onClearError: () => void;
  onSubmit: (fields: { name: string; host: string; portText: string }) => Promise<boolean>;
}) {
  const [name, setName] = useState("");
  const [host, setHost] = useState("");
  const [portText, setPortText] = useState("7777");
  const inputSurface = {
    color: palette.text,
    borderColor: palette.border,
    backgroundColor: palette.canvas,
  };

  const handlePress = () => {
    void onSubmit({ name, host, portText }).then((ok) => {
      if (!ok) return;
      setName("");
      setHost("");
      setPortText("7777");
    });
  };

  return (
    <Card palette={palette}>
      <Text style={[styles.sectionTitle, { color: palette.text }]}>{t.desktopViewer.byAddress}</Text>
      <View style={styles.formRow}>
        <View style={styles.field}>
          <Text style={[styles.label, { color: palette.muted }]}>
            {language === "ko" ? "컴퓨터 이름" : "Computer name"}
          </Text>
          <TextInput
            accessibilityLabel={language === "ko" ? "컴퓨터 이름" : "Computer name"}
            value={name}
            onChangeText={(value) => {
              onClearError();
              setName(value);
            }}
            placeholder={language === "ko" ? "예: Studio Linux" : "e.g. Studio Linux"}
            placeholderTextColor={palette.muted}
            style={[styles.input, inputSurface]}
          />
        </View>
        <View style={styles.field}>
          <Text style={[styles.label, { color: palette.muted }]}>{t.desktopViewer.host}</Text>
          <TextInput
            accessibilityLabel={t.desktopViewer.host}
            value={host}
            onChangeText={(value) => {
              onClearError();
              setHost(value);
            }}
            placeholder="192.168.1.20"
            placeholderTextColor={palette.muted}
            autoCapitalize="none"
            autoCorrect={false}
            style={[styles.input, inputSurface]}
          />
        </View>
        <View style={styles.portField}>
          <Text style={[styles.label, { color: palette.muted }]}>{t.desktopViewer.port}</Text>
          <TextInput
            accessibilityLabel={t.desktopViewer.port}
            value={portText}
            onChangeText={(value) => {
              onClearError();
              setPortText(value);
            }}
            keyboardType="numeric"
            style={[styles.input, styles.tabularInput, inputSurface]}
          />
        </View>
      </View>
      {formError ? (
        <Text
          accessibilityRole="alert"
          accessibilityLiveRegion="polite"
          style={[styles.formError, { color: palette.danger }]}
        >
          {formError}
        </Text>
      ) : null}
      <View style={styles.actionRow}>
        <ActionButton
          label={language === "ko" ? "컴퓨터 추가" : "Add computer"}
          glyph="plus"
          onPress={handlePress}
          disabled={saving}
          palette={palette}
          variant={primaryAction ? "primary" : "secondary"}
        />
      </View>
    </Card>
  );
}

function NearbyComputersCard({
  discovered,
  scanning,
  scanError,
  language,
  palette,
  onScan,
  onUseComputer,
}: {
  discovered: SavedComputerView[];
  scanning: boolean;
  scanError: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onScan: () => void;
  onUseComputer: (computer: SavedComputerView) => void;
}) {
  return (
    <Card palette={palette}>
      <View style={styles.cardHeader}>
        <Text style={[styles.sectionTitle, { color: palette.text }]}>
          {language === "ko" ? "같은 네트워크의 컴퓨터" : "Nearby computers"}
        </Text>
        <ActionButton
          label={scanButtonLabel(scanning, language)}
          glyph="refresh"
          onPress={onScan}
          disabled={scanning}
          palette={palette}
          compact
        />
      </View>
      {scanError ? (
        <Text style={[styles.probeError, { color: palette.danger }]}>{scanError}</Text>
      ) : null}
      {discovered.length === 0 ? (
        <Text style={[styles.subhead, { color: palette.muted }]}>
          {scanEmptyCopy(scanning, language)}
        </Text>
      ) : (
        discovered.map((computer) => {
          const key = computerId(computer);
          return (
            <View key={key} style={[styles.computerRow, { borderTopColor: palette.line }]}>
              <View style={styles.computerCopy}>
                <Text style={[styles.computerName, { color: palette.text }]}>{computer.name}</Text>
                <Text style={[styles.computerAddr, { color: palette.muted }]}>{key}</Text>
              </View>
              <ActionButton
                label={language === "ko" ? "추가하고 연결" : "Add & connect"}
                glyph="plus"
                accessibilityLabel={`${language === "ko" ? "추가하고 연결" : "Add & connect"}: ${computer.name}`}
                onPress={() => onUseComputer(computer)}
                palette={palette}
                compact
              />
            </View>
          );
        })
      )}
    </Card>
  );
}

function PairingCodePrompt({
  computerName,
  pairingBusy,
  pairError,
  language,
  palette,
  onPair,
  onCancelPair,
}: {
  computerName: string;
  pairingBusy: boolean;
  pairError: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onPair: (code: string) => void;
  onCancelPair: () => void;
}) {
  const [code, setCode] = useState("");
  const inputSurface = {
    color: palette.text,
    borderColor: palette.border,
    backgroundColor: palette.canvas,
  };
  const submitLabel = pairingBusy
    ? language === "ko"
      ? "승인 대기 중…"
      : "Waiting…"
    : language === "ko"
      ? "연결 요청"
      : "Pair";

  return (
    <View style={[styles.catalogBox, { backgroundColor: palette.subtle, borderColor: palette.line }]}>
      <Text style={[styles.catalogTitle, { color: palette.text }]}>
        {language === "ko"
          ? `${computerName}의 6자리 연결 코드를 입력하세요`
          : `Enter the 6-digit pairing code shown on ${computerName}`}
      </Text>
      <View style={styles.pairRow}>
        <TextInput
          accessibilityLabel={language === "ko" ? "6자리 연결 코드" : "6-digit pairing code"}
          value={code}
          onChangeText={setCode}
          placeholder="123456"
          placeholderTextColor={palette.muted}
          keyboardType="numeric"
          style={[styles.input, styles.codeInput, styles.tabularInput, inputSurface]}
        />
        <ActionButton
          label={submitLabel}
          glyph="shield"
          onPress={() => onPair(code)}
          disabled={pairingBusy}
          palette={palette}
          variant="primary"
          compact
        />
        {pairingBusy ? (
          <ActionButton
            label={language === "ko" ? "취소" : "Cancel"}
            glyph="close"
            onPress={onCancelPair}
            palette={palette}
            variant="ghost"
            compact
          />
        ) : null}
      </View>
      {pairError ? (
        <Text
          accessibilityRole="alert"
          accessibilityLiveRegion="polite"
          style={[styles.formError, { color: palette.danger }]}
        >
          {pairError}
        </Text>
      ) : null}
    </View>
  );
}

function DisplayListPanel({
  computer,
  displays,
  openingKey,
  language,
  palette,
  onOpenDisplay,
}: {
  computer: SavedComputerView;
  displays: HostSourceView[];
  openingKey: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onOpenDisplay: (display: HostSourceView) => void;
}) {
  const title =
    language === "ko"
      ? `열 수 있는 화면 (${displays.length})`
      : `Available displays (${displays.length})`;
  const emptyText =
    language === "ko"
      ? "허용된 화면이 없습니다. 호스트의 기기 관리에서 화면을 허용하세요."
      : "No displays granted yet. Approve screens in the host's Paired Devices tab.";

  return (
    <View style={[styles.catalogBox, { backgroundColor: palette.subtle, borderColor: palette.line }]}>
      <Text style={[styles.catalogTitle, { color: palette.text }]}>{title}</Text>
      {displays.length === 0 ? (
        <Text style={[styles.subhead, { color: palette.muted }]}>{emptyText}</Text>
      ) : (
        displays.map((display, index) => {
          const displayKey = `${computerId(computer)}:${display.sourceId ?? display.index}`;
          const openLabel =
            openingKey === displayKey
              ? language === "ko"
                ? "여는 중…"
                : "Opening…"
              : language === "ko"
                ? "화면 열기"
                : "Open display";
          return (
            <View
              key={display.sourceId ?? `disp-${display.index}`}
              style={[styles.displayRow, { borderTopColor: palette.line }]}
            >
              <View style={styles.computerCopy}>
                <Text style={[styles.computerName, { color: palette.text }]}>{display.name}</Text>
                <Text style={[styles.computerAddr, { color: palette.muted }]}>
                  {`${display.width} × ${display.height}`}
                </Text>
              </View>
              <ActionButton
                label={openLabel}
                accessibilityLabel={`${openLabel}: ${computer.name} ${display.name}`}
                onPress={() => onOpenDisplay(display)}
                disabled={openingKey !== null}
                palette={palette}
                variant={index === 0 ? "primary" : "secondary"}
                compact
              />
            </View>
          );
        })
      )}
    </View>
  );
}

function ComputerCatalogPanel({
  computer,
  catalog,
  pairingBusy,
  openingKey,
  pairError,
  language,
  palette,
  onPair,
  onCancelPair,
  onOpenDisplay,
}: {
  computer: SavedComputerView;
  catalog: ViewerCatalogResult;
  pairingBusy: boolean;
  openingKey: string | null;
  pairError: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onPair: (code: string) => void;
  onCancelPair: () => void;
  onOpenDisplay: (display: HostSourceView) => void;
}) {
  if (catalog.unauthorized) {
    return (
      <PairingCodePrompt
        computerName={computer.name}
        pairingBusy={pairingBusy}
        pairError={pairError}
        language={language}
        palette={palette}
        onPair={onPair}
        onCancelPair={onCancelPair}
      />
    );
  }
  if (catalog.status === "error") {
    return (
      <View style={[styles.catalogBox, { backgroundColor: palette.subtle, borderColor: palette.line }]}>
        <Text style={[styles.probeError, { color: palette.danger }]}>{catalog.error}</Text>
      </View>
    );
  }
  return (
    <DisplayListPanel
      computer={computer}
      displays={catalog.displays}
      openingKey={openingKey}
      language={language}
      palette={palette}
      onOpenDisplay={onOpenDisplay}
    />
  );
}

function formatProbeBadge(probe: ProbeResultView, language: SupportedLanguage): string {
  if (!probe.reachable) return language === "ko" ? "연결 안 됨" : "Unreachable";
  return language === "ko" ? `응답함 · ${probe.latency}ms` : `Reachable · ${probe.latency}ms`;
}

function formatConnectAction(connecting: boolean, language: SupportedLanguage): string {
  if (connecting) return language === "ko" ? "연결 중…" : "Connecting…";
  return language === "ko" ? "화면 목록" : "Displays";
}

function formatProbeAction(probing: boolean, language: SupportedLanguage): string {
  if (probing) return language === "ko" ? "확인 중…" : "Checking…";
  return language === "ko" ? "연결 확인" : "Check";
}

function SavedComputerRow({
  computer,
  highlightConnect,
  probe,
  probing,
  catalog,
  connecting,
  pairingBusy,
  openingKey,
  pairError,
  language,
  palette,
  onConnect,
  onPair,
  onCancelPair,
  onOpenDisplay,
  onProbe,
  onForget,
}: {
  computer: SavedComputerView;
  highlightConnect: boolean;
  probe?: ProbeResultView;
  probing: boolean;
  catalog?: ViewerCatalogResult;
  connecting: boolean;
  pairingBusy: boolean;
  openingKey: string | null;
  pairError: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onConnect: () => void;
  onPair: (code: string) => void;
  onCancelPair: () => void;
  onOpenDisplay: (display: HostSourceView) => void;
  onProbe: () => void;
  onForget: () => void;
}) {
  const key = computerId(computer);
  const probeError = probe && !probe.reachable && probe.error ? probe.error : null;

  return (
    <View style={[styles.computerBlock, { borderTopColor: palette.line }]}>
      <View style={styles.computerHeaderRow}>
        <View style={styles.computerCopy}>
          <View style={styles.titleLine}>
            <FitText style={[styles.computerName, { color: palette.text }]}>{computer.name}</FitText>
            {probe ? (
              <Badge
                label={formatProbeBadge(probe, language)}
                tone={probe.reachable ? "live" : "danger"}
                palette={palette}
              />
            ) : null}
          </View>
          <Text style={[styles.computerAddr, { color: palette.muted }]}>{key}</Text>
          {probeError ? (
            <Text style={[styles.probeError, { color: palette.danger }]}>{probeError}</Text>
          ) : null}
        </View>
        <View style={styles.actionRow}>
          <ActionButton
            label={formatConnectAction(connecting, language)}
            accessibilityLabel={`${formatConnectAction(false, language)}: ${computer.name}`}
            onPress={onConnect}
            disabled={connecting}
            palette={palette}
            variant={highlightConnect ? "primary" : "secondary"}
            compact
          />
          <ActionButton
            label={formatProbeAction(probing, language)}
            glyph="refresh"
            accessibilityLabel={`${formatProbeAction(probing, language)}: ${computer.name}`}
            onPress={onProbe}
            disabled={probing}
            palette={palette}
            variant="ghost"
            compact
          />
          <ActionButton
            label={language === "ko" ? "삭제" : "Remove"}
            glyph="close"
            accessibilityLabel={`${language === "ko" ? "삭제" : "Remove"}: ${computer.name}`}
            onPress={onForget}
            palette={palette}
            variant="ghost"
            compact
          />
        </View>
      </View>

      {catalog ? (
        <ComputerCatalogPanel
          computer={computer}
          catalog={catalog}
          pairingBusy={pairingBusy}
          openingKey={openingKey}
          pairError={pairError}
          language={language}
          palette={palette}
          onPair={onPair}
          onCancelPair={onCancelPair}
          onOpenDisplay={onOpenDisplay}
        />
      ) : null}
    </View>
  );
}

function useViewerHubModel(
  bridge: HostDesktopBridge,
  language: SupportedLanguage,
  onOpenStream: (computer: SavedComputerView, display: HostSourceView) => Promise<void>,
) {
  const [computers, setComputers] = useState<SavedComputerView[]>([]);
  const [discovered, setDiscovered] = useState<SavedComputerView[]>([]);
  const [scanning, setScanning] = useState(false);
  const [scanError, setScanError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [probingKey, setProbingKey] = useState<string | null>(null);
  const [probes, setProbes] = useState<Record<string, ProbeResultView>>({});
  const [connectingKey, setConnectingKey] = useState<string | null>(null);
  const [catalogs, setCatalogs] = useState<Record<string, ViewerCatalogResult>>({});
  const [pairingKey, setPairingKey] = useState<string | null>(null);
  const [pairErrors, setPairErrors] = useState<Record<string, string | null>>({});
  const [openingKey, setOpeningKey] = useState<string | null>(null);
  const pairAttemptRef = useRef(0);
  const forgetEpoch = useRef(new Map<string, number>());

  useEffect(
    () => () => {
      pairAttemptRef.current += 1;
    },
    [],
  );

  const loadComputers = useCallback(async () => {
    setLoadError(null);
    try {
      setComputers(await bridge.listViewerComputers());
    } catch (cause) {
      setLoadError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setLoading(false);
    }
  }, [bridge]);

  useEffect(() => {
    void loadComputers();
  }, [loadComputers]);

  const scanNearby = async () => {
    setScanning(true);
    setScanError(null);
    try {
      setDiscovered(await bridge.discoverViewerComputers());
    } catch (cause) {
      setScanError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setScanning(false);
    }
  };

  const connectComputer = async (computer: SavedComputerView) => {
    const key = computerId(computer);
    const epoch = forgetEpoch.current.get(key) ?? 0;
    const current = () => (forgetEpoch.current.get(key) ?? 0) === epoch;
    setConnectingKey(key);
    setPairErrors((prev) => ({ ...prev, [key]: null }));
    try {
      const result = await bridge.loadViewerCatalog(computer.host, computer.port);
      if (current()) setCatalogs({ [key]: result });
    } catch (cause) {
      if (current()) {
        setCatalogs({
          [key]: {
            status: "error",
            unauthorized: false,
            error: String(cause instanceof Error ? cause.message : cause),
            displays: [],
          },
        });
      }
    } finally {
      if (current()) setConnectingKey((prev) => (prev === key ? null : prev));
    }
  };

  const useDiscovered = async (computer: SavedComputerView) => {
    setLoadError(null);
    try {
      setComputers(await bridge.saveViewerComputer(computer));
      await connectComputer(computer);
    } catch (cause) {
      setLoadError(String(cause instanceof Error ? cause.message : cause));
    }
  };

  const pairComputer = async (computer: SavedComputerView, code: string) => {
    const key = computerId(computer);
    const digits = code.replace(/\D/g, "");
    if (digits.length !== 6) {
      setPairErrors((prev) => ({
        ...prev,
        [key]: language === "ko" ? "6자리 숫자 코드를 입력하세요." : "Enter a 6-digit pairing code.",
      }));
      return;
    }
    setPairingKey(key);
    setPairErrors((prev) => ({ ...prev, [key]: null }));
    const attempt = ++pairAttemptRef.current;
    const superseded = () => pairAttemptRef.current !== attempt;
    try {
      let outcome = await bridge.pairViewerComputer(
        computer.host,
        computer.port,
        digits,
        "Leftcar Desktop",
      );
      const deadline = Date.now() + 46_000;
      while (outcome.status === "pending" && Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 300));
        if (superseded()) return;
        outcome = await bridge.viewerPairState();
      }
      if (superseded()) return;
      if (outcome.status === "paired") {
        await connectComputer(computer);
      } else if (outcome.status !== "cancelled") {
        setPairErrors((prev) => ({
          ...prev,
          [key]:
            outcome.detail ||
            (language === "ko" ? "페어링이 완료되지 않았습니다." : "Pairing did not complete."),
        }));
      }
    } catch (cause) {
      if (superseded()) return;
      setPairErrors((prev) => ({
        ...prev,
        [key]: String(cause instanceof Error ? cause.message : cause),
      }));
    } finally {
      if (!superseded()) setPairingKey(null);
    }
  };

  const openDisplay = async (computer: SavedComputerView, display: HostSourceView) => {
    const key = `${computerId(computer)}:${display.sourceId ?? display.index}`;
    setOpeningKey(key);
    setLoadError(null);
    try {
      await onOpenStream(computer, display);
    } catch (cause) {
      setLoadError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setOpeningKey(null);
    }
  };

  const saveComputer = async ({
    name,
    host,
    portText,
  }: {
    name: string;
    host: string;
    portText: string;
  }): Promise<boolean> => {
    const trimmedHost = host.trim();
    const trimmedPort = portText.trim();
    const parsedPort = /^\d+$/.test(trimmedPort) ? Number(trimmedPort) : Number.NaN;
    if (!trimmedHost) {
      setFormError(language === "ko" ? "컴퓨터 주소를 입력하세요." : "Enter a computer address.");
      return false;
    }
    if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
      setFormError(language === "ko" ? "포트는 1~65535 사이 숫자여야 합니다." : "Port must be 1–65535.");
      return false;
    }
    setSaving(true);
    setFormError(null);
    try {
      setComputers(
        await bridge.saveViewerComputer({
          name: name.trim() || trimmedHost,
          host: trimmedHost,
          port: parsedPort,
        }),
      );
      return true;
    } catch (cause) {
      setFormError(String(cause instanceof Error ? cause.message : cause));
      return false;
    } finally {
      setSaving(false);
    }
  };

  const probeComputer = async (computer: SavedComputerView) => {
    const key = computerId(computer);
    const epoch = forgetEpoch.current.get(key) ?? 0;
    const current = () => (forgetEpoch.current.get(key) ?? 0) === epoch;
    setProbingKey(key);
    try {
      const result = await bridge.probeComputer(computer.host, computer.port);
      if (current()) setProbes((prev) => ({ ...prev, [key]: result }));
    } catch (cause) {
      if (current()) {
        setProbes((prev) => ({
          ...prev,
          [key]: { reachable: false, latency: 0, error: String(cause instanceof Error ? cause.message : cause) },
        }));
      }
    } finally {
      if (current()) setProbingKey((prev) => (prev === key ? null : prev));
    }
  };

  const forgetComputer = async (computer: SavedComputerView) => {
    const key = computerId(computer);
    forgetEpoch.current.set(key, (forgetEpoch.current.get(key) ?? 0) + 1);
    setLoadError(null);
    if (pairingKey === key) cancelPair();
    setCatalogs((prev) => withoutKey(prev, key));
    setProbes((prev) => withoutKey(prev, key));
    setPairErrors((prev) => withoutKey(prev, key));
    try {
      setComputers(await bridge.forgetViewerComputer(computer.host, computer.port));
    } catch (cause) {
      setLoadError(String(cause instanceof Error ? cause.message : cause));
    }
  };

  function cancelPair() {
    pairAttemptRef.current += 1;
    void bridge.cancelViewerPair();
    setPairingKey(null);
  }

  return {
    computers,
    discovered,
    scanning,
    scanError,
    loading,
    loadError,
    formError,
    saving,
    probingKey,
    probes,
    connectingKey,
    catalogs,
    pairingKey,
    pairErrors,
    openingKey,
    clearFormError: () => setFormError(null),
    loadComputers,
    scanNearby,
    connectComputer,
    useDiscovered,
    pairComputer,
    cancelPair,
    openDisplay,
    saveComputer,
    probeComputer,
    forgetComputer,
  };
}

export function ViewerHubSection({
  bridge,
  language,
  t,
  palette,
  onOpenStream,
}: {
  bridge: HostDesktopBridge;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onOpenStream: (computer: SavedComputerView, display: HostSourceView) => Promise<void>;
}) {
  const model = useViewerHubModel(bridge, language, onOpenStream);
  const emptyMessage =
    language === "ko"
      ? "아직 저장된 컴퓨터가 없습니다. 주변을 찾거나 아래에서 주소를 입력하세요."
      : "No saved computers yet. Scan nearby or add one by address.";

  return (
    <View style={styles.container}>
      <View style={styles.header}>
        <Text style={[styles.heading, { color: palette.text }]}>{t.host.desktopConnect}</Text>
        <Text style={[styles.subhead, { color: palette.muted }]}>
          {language === "ko"
            ? "다른 컴퓨터를 찾아 연결하고 원격 화면을 바로 엽니다."
            : "Find or add another computer and open its displays directly."}
        </Text>
      </View>

      {model.loadError ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={model.loadError}
          actionLabel={t.common.refresh}
          actionGlyph="refresh"
          onAction={model.loadComputers}
        />
      ) : null}

      <Card palette={palette}>
        <Text style={[styles.sectionTitle, { color: palette.text }]}>
          {language === "ko"
            ? `저장된 컴퓨터 (${model.computers.length})`
            : `Saved Computers (${model.computers.length})`}
        </Text>
        {model.loading ? (
          <Text style={[styles.subhead, { color: palette.muted }]}>{t.desktopViewer.loading}</Text>
        ) : model.computers.length === 0 ? (
          <Text style={[styles.subhead, { color: palette.muted }]}>{emptyMessage}</Text>
        ) : (
          model.computers.map((computer, index) => {
            const key = computerId(computer);
            const openCatalog = Object.values(model.catalogs)[0];
            const hasOpenAction =
              openCatalog !== undefined &&
              (openCatalog.unauthorized || (openCatalog.status === "ok" && openCatalog.displays.length > 0));
            return (
              <SavedComputerRow
                key={key}
                computer={computer}
                highlightConnect={index === 0 && !hasOpenAction}
                probe={model.probes[key]}
                probing={model.probingKey === key}
                catalog={model.catalogs[key]}
                connecting={model.connectingKey === key}
                pairingBusy={model.pairingKey === key}
                openingKey={model.openingKey}
                pairError={model.pairErrors[key] ?? null}
                language={language}
                palette={palette}
                onConnect={() => {
                  void model.connectComputer(computer);
                }}
                onPair={(code) => {
                  void model.pairComputer(computer, code);
                }}
                onCancelPair={model.cancelPair}
                onOpenDisplay={(display) => {
                  void model.openDisplay(computer, display);
                }}
                onProbe={() => {
                  void model.probeComputer(computer);
                }}
                onForget={() => {
                  void model.forgetComputer(computer);
                }}
              />
            );
          })
        )}
      </Card>

      <NearbyComputersCard
        discovered={model.discovered}
        scanning={model.scanning}
        scanError={model.scanError}
        language={language}
        palette={palette}
        onScan={() => {
          void model.scanNearby();
        }}
        onUseComputer={(computer) => {
          void model.useDiscovered(computer);
        }}
      />

      <AddComputerCard
        language={language}
        t={t}
        palette={palette}
        saving={model.saving}
        primaryAction={model.computers.length === 0}
        formError={model.formError}
        onClearError={model.clearFormError}
        onSubmit={model.saveComputer}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { gap: 16 },
  header: { gap: 4 },
  cardHeader: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  heading: { fontSize: 22, fontWeight: "700", lineHeight: 28 },
  subhead: { fontSize: 13, lineHeight: 18 },
  sectionTitle: { fontSize: 15, fontWeight: "700", lineHeight: 20 },
  formRow: { flexDirection: "row", gap: 10, flexWrap: "wrap" },
  field: { flex: 1, minWidth: 160, gap: 6 },
  portField: { width: 104, gap: 6 },
  label: { fontSize: 12, fontWeight: "600", lineHeight: 16 },
  input: {
    minHeight: desktopMetrics.buttonMinHeight,
    borderWidth: 1,
    borderRadius: desktopMetrics.controlRadius,
    paddingHorizontal: 10,
    paddingVertical: 8,
    fontSize: 14,
  },
  codeInput: { width: 140 },
  tabularInput: { fontVariant: ["tabular-nums"] },
  formError: { fontSize: 13, fontWeight: "600", lineHeight: 18 },
  actionRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  pairRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  computerBlock: { paddingTop: 12, borderTopWidth: 1, gap: 10 },
  computerHeaderRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  computerRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    paddingTop: 12,
    borderTopWidth: 1,
    flexWrap: "wrap",
  },
  computerCopy: { flex: 1, minWidth: 180, gap: 4 },
  titleLine: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  computerName: { fontSize: 15, fontWeight: "600", lineHeight: 20 },
  computerAddr: { fontSize: 13, fontVariant: ["tabular-nums"] },
  probeError: { fontSize: 12, lineHeight: 16 },
  catalogBox: {
    padding: 12,
    borderRadius: 8,
    borderWidth: 1,
    gap: 8,
  },
  catalogTitle: { fontSize: 13, fontWeight: "600", lineHeight: 18 },
  displayRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    paddingTop: 8,
    borderTopWidth: 1,
    flexWrap: "wrap",
  },
});
