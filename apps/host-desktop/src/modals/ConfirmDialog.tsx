import type { ReactNode } from "react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import Modal from "../Modal";
import { DialogPanel } from "./DialogPanel";
import { Button, Notice, Text } from "../ui/primitives";

/** One structure for every "do you really want to" decision in this window. */
export function ConfirmDialog({
  title,
  titleId,
  closeLabel,
  subject,
  detail,
  summary,
  cancelLabel,
  confirmLabel,
  confirmIcon,
  busy = false,
  error,
  t,
  onCancel,
  onConfirm,
}: {
  title: string;
  titleId: string;
  closeLabel: string;
  /** What the decision is about, e.g. a screen or a device name. */
  subject?: ReactNode;
  /** Its address or another exact identifier the user may need to compare. */
  detail?: ReactNode;
  /** What confirming does. */
  summary: string;
  cancelLabel: string;
  confirmLabel: string;
  confirmIcon?: ReactNode;
  busy?: boolean;
  error?: string | null;
  t: TranslationSchema;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Modal
      labelledBy={titleId}
      onClose={() => {
        if (!busy) onCancel();
      }}
    >
      <DialogPanel
        title={title}
        titleId={titleId}
        closeLabel={closeLabel}
        onClose={onCancel}
        busy={busy}
        size="compact"
      >
        <div className="min-h-0 space-y-4 overflow-y-auto p-4">
          <div className="space-y-1">
            {subject && (
              <Text className="block break-words font-semibold">{subject}</Text>
            )}
            {detail && (
              <Text variant="code" tone="muted" className="block break-all">
                {detail}
              </Text>
            )}
          </div>
          <p className="text-body text-muted-foreground">{summary}</p>
          {error && (
            <Notice tone="error">
              <Text>{error}</Text>
            </Notice>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="ghost" disabled={busy} onClick={onCancel}>
              {cancelLabel}
            </Button>
            <Button variant="danger" busy={busy} onClick={onConfirm}>
              {confirmIcon}
              {confirmLabel}
            </Button>
          </div>
        </div>
      </DialogPanel>
    </Modal>
  );
}
