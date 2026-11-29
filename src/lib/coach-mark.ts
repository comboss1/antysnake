/** Donut's feature-tip anchors; AntySnake has no tips, so anchors are inert. */
export type CoachAnchorId = string;
export function tipAnchor(_id: CoachAnchorId, _side?: string): Record<string, string> {
  return {};
}
