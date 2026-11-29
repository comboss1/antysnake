import { FaEdge } from "react-icons/fa";
import { LuAppWindow } from "react-icons/lu";
import { SiBrave, SiFirefoxbrowser, SiGooglechrome, SiMullvad } from "react-icons/si";
import { TbBrandFirefox } from "react-icons/tb";

const ICONS: Record<string, React.ComponentType<{ className?: string; "aria-hidden"?: boolean }>> = {
  mullvad: SiMullvad,
  camoufox: TbBrandFirefox,
  firefox: SiFirefoxbrowser,
  chrome: SiGooglechrome,
  edge: FaEdge,
  brave: SiBrave,
  custom: LuAppWindow,
};

export function EngineIcon({ engine, className }: { engine: string; className?: string }) {
  const Icon = ICONS[engine] ?? LuAppWindow;
  return <Icon className={className} aria-hidden={true} />;
}
