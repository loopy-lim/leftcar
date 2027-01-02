import type { TranslationSchema } from "@leftcar/ui-tokens";
import { ConfirmDialog } from "./modals/ConfirmDialog";
export interface RevokeConfirm {
  deviceId: string | null;
  name: string | null;
}
interface RevokeConfirmDialogProps {
  confirm: RevokeConfirm;
  revoking: string | null;
  error?: string | null;
  t: TranslationSchema;
  onCancel: () => void;
  onConfirm: () => void;
}
export default function RevokeConfirmDialog({
  confirm,
  revoking,
  error,
  t,
  onCancel,
  onConfirm,
}: RevokeConfirmDialogProps) {
  const busy = revoking !== null;
  return (
    <ConfirmDialog
      title={t.host.revokeConfirmTitle}
      titleId="revoke-confirm-title"
      closeLabel={t.common.close}
      subject={confirm.name ?? undefined}
      summary={
        confirm.deviceId
          ? t.host.revokeConfirmDesc
          : t.host.revokeConfirmAllDesc
      }
      cancelLabel={t.common.cancel}
      confirmLabel={busy ? t.host.revoking : error ? t.common.retry : t.host.revoke}
      busy={busy}
      error={error}
      t={t}
      onCancel={() => {
        if (!busy) onCancel();
      }}
      onConfirm={onConfirm}
    />
  );
}
