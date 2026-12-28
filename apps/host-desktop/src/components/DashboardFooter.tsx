import { Check, Copy } from "lucide-react";
import { interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import { formatHostAddress } from "../hostState";
import { Button, Text } from "../ui/primitives";
export interface DashboardFooterProps {
  controlPort: number;
  lanIp: string | null;
  copiedToast: boolean;
  clipboardShare: boolean;
  privacyCurtain: boolean;
  t: TranslationSchema;
  onCopyAddress: () => void;
}
export function DashboardFooter(props: DashboardFooterProps) {
  const { t } = props;
  const addressText = formatHostAddress(props.lanIp, props.controlPort);
  const privacyLabels = [
    props.clipboardShare ? t.host.clipboardShareLabel : null,
    props.privacyCurtain ? t.host.privacyCurtainLabel : null,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <footer className="shrink-0 border-t border-outline bg-surface">
      <div className="dashboard-rail flex min-h-14 flex-wrap items-center justify-between gap-x-3 gap-y-1 py-1">
        <Button
          variant="ghost"
          size="compact"
          disabled={!props.lanIp}
          onClick={props.onCopyAddress}
          title={t.host.computerAddressLabel}
          className="max-w-full flex-wrap justify-start px-0"
        >
          <Text variant="caption" tone="muted">
            {t.host.computerAddressLabel}
          </Text>
          <Text variant="code" className="break-all">
            {props.lanIp ? addressText : t.host.unknownTransport}
          </Text>
          {props.copiedToast ? <Check size={16} aria-hidden="true" /> : <Copy size={16} aria-hidden="true" />}
        </Button>
        <span role="status" className="sr-only">
          {props.copiedToast ? interpolate(t.host.addressCopied, { address: addressText }) : ""}
        </span>
        {privacyLabels && (
          <Text
            variant="caption"
            tone="muted"
            aria-label={t.host.privacySection}
            className="break-words"
          >
            {privacyLabels}
          </Text>
        )}
      </div>
    </footer>
  );
}
export default DashboardFooter;
