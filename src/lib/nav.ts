import {
  Activity,
  BarChart3,
  Bot,
  Building2,
  CircleCheck,
  Handshake,
  LayoutGrid,
  type LucideIcon,
  Megaphone,
  MessagesSquare,
  Plug,
  Settings,
  Sparkles,
  Target,
  Users,
  Workflow,
} from "lucide-react";
import type { Entity } from "@/lib/api";

export interface NavItem {
  path: string;
  label: string;
  icon: LucideIcon;
  /** Set for modules that are not built yet. Remove it when the module ships. */
  planned?: string;
}

export const mainNav: NavItem[] = [
  { path: "/", label: "Overview", icon: LayoutGrid },
  { path: "/crm", label: "CRM", icon: Activity },
  { path: "/leads", label: "Leads", icon: Target },
  { path: "/companies", label: "Companies", icon: Building2 },
  { path: "/contacts", label: "Contacts", icon: Users },
  { path: "/deals", label: "Deals & Pipeline", icon: Handshake },
  {
    path: "/campaigns",
    label: "Campaigns",
    icon: Megaphone,
    planned: "Prospect research, qualification and scoring, organised into acquisition campaigns.",
  },
  {
    path: "/agents",
    label: "AI Agents",
    icon: Bot,
    planned: "Agents that research, qualify and draft for you, using only the tools you allow.",
  },
  {
    path: "/automations",
    label: "Automations",
    icon: Workflow,
    planned: "Workflows that run on triggers and schedules, and resume after a restart.",
  },
  {
    path: "/approvals",
    label: "Approvals",
    icon: CircleCheck,
    planned: "Review, edit, approve or reject every sensitive action an agent proposes.",
  },
  {
    path: "/conversations",
    label: "Conversations",
    icon: MessagesSquare,
    planned: "Email accounts, templates, drafts and reply history.",
  },
  {
    path: "/analytics",
    label: "Analytics",
    icon: BarChart3,
    planned: "Conversion, revenue, campaign and AI usage reports.",
  },
];

export const bottomNav: NavItem[] = [
  {
    path: "/providers",
    label: "AI Providers",
    icon: Sparkles,
    planned: "Connect OpenAI, Anthropic, Gemini, DeepSeek, OpenRouter, Ollama or a compatible endpoint with your own key.",
  },
  {
    path: "/integrations",
    label: "Integrations",
    icon: Plug,
    planned: "Research and communication services used by agents and workflows.",
  },
  { path: "/settings", label: "Settings", icon: Settings },
];

export const entityPath: Record<Entity, string> = {
  company: "/companies",
  contact: "/contacts",
  lead: "/leads",
  deal: "/deals",
};
export const recordPath = (entity: Entity, id: string) => `${entityPath[entity]}?id=${id}`;
