import { Boxes, CalendarRange, HardDriveDownload, Layers, LayoutDashboard, Orbit, Search, Settings, type LucideIcon } from "lucide-react";
import type { Section } from "./store";

export const SECTIONS: { id: Section; name: string; icon: LucideIcon }[] = [
  { id: "overview", name: "Overview", icon: LayoutDashboard },
  { id: "explore", name: "Explore", icon: Orbit },
  { id: "spaces", name: "Spaces", icon: Layers },
  { id: "collections", name: "Collections", icon: Boxes },
  { id: "timeline", name: "Timeline", icon: CalendarRange },
  { id: "search", name: "Search", icon: Search },
  { id: "indexing", name: "Indexing", icon: HardDriveDownload },
  { id: "settings", name: "Settings", icon: Settings },
];
