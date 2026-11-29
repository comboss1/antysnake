export type LaunchStage =
  | "queued"
  | "preparing"
  | "network"
  | "extensions"
  | "starting"
  | "running"
  | "failed"
  | "cancelled";
export interface LaunchEvent {
  id: string;
  stage: LaunchStage;
  timestamp: number;
  error?: string | null;
}
const NONE: LaunchEvent[] = [];
/** The backend reports no launch stages yet; the launch ring just turns. */
export function useLaunchActivity(_profileId: string): LaunchEvent[] {
  return NONE;
}
