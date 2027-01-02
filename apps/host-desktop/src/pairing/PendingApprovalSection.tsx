import { Check, Smartphone } from "lucide-react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import { Text, View } from "react-native-web";
import { Heading } from "../ui/Heading";
import { body, caption, code, row } from "../ui/nativeStyles";
import { NativeAction } from "../ui/NativeAction";
import { Notice } from "../ui/primitives";
export interface PendingPairingView {
  offer_id: string;
  device_name: string;
  requested_at: string;
}
interface PendingApprovalSectionProps {
  requests: PendingPairingView[];
  busyId: string | null;
  onApprove: (offerId: string) => void;
  onDeny: (offerId: string) => void;
  t: TranslationSchema;
}
export default function PendingApprovalSection({
  requests,
  busyId,
  onApprove,
  onDeny,
  t,
}: PendingApprovalSectionProps) {
  if (requests.length === 0) return null;
  return (
    <Notice className="space-y-3" aria-label={t.host.pairApprovalCardTitle}>
      <View style={{ gap: 4 }}>
        <View style={row}>
          <Smartphone size={18} aria-hidden="true" />
          <Heading level={3}>{t.host.pairApprovalCardTitle}</Heading>
          <Text style={code}>{requests.length}</Text>
        </View>
        <Text style={caption}>{t.host.pairApprovalCardHint}</Text>
      </View>
      <View {...{ role: "list" }}>
        {requests.map((request, index) => (
          <View {...{ role: "listitem" }} key={request.offer_id}
            style={[row, { gap: 12, justifyContent: "space-between", borderColor: "var(--ui-line)",
              borderTopWidth: index ? 1 : 0, paddingTop: index ? 12 : 0, paddingBottom: index < requests.length - 1 ? 12 : 0 }]}>
            <View style={{ flexGrow: 1, flexBasis: 112, maxWidth: "100%" }}>
              <Text style={[body, { fontWeight: "600" }]}>{request.device_name}</Text>
              <Text style={caption}>{request.requested_at}</Text>
            </View>
            <View style={row}>
              <NativeAction
                busy={busyId === request.offer_id}
                disabled={busyId !== null}
                minHeight={44}
                onPress={() => onApprove(request.offer_id)}
                accessibilityLabel={`${request.device_name}: ${t.host.pairApprovalAllow}`}
                icon={<Check size={16} color="var(--ui-primary-foreground)" aria-hidden="true" />}
                label={busyId === request.offer_id ? t.host.remoteInputProcessing : t.host.pairApprovalAllow}
              />
              <NativeAction secondary minHeight={44}
                disabled={busyId !== null}
                onPress={() => onDeny(request.offer_id)}
                accessibilityLabel={`${request.device_name}: ${t.host.pairApprovalDeny}`}
                label={t.host.pairApprovalDeny}
              />
            </View>
          </View>
        ))}
      </View>
    </Notice>
  );
}
