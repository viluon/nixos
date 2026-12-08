import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { Toast, showToast } from "@vicinae/api";

const run = promisify(execFile);

type NiriWindow = {
  id: number;
  app_id: string | null;
  title: string | null;
  workspace_id: number | null;
  is_focused: boolean;
  layout: { pos_in_scrolling_layout: [number, number] | null };
};

type Column = {
  windowId: number;
  projectNumber: number | undefined;
};

async function niri(...args: string[]): Promise<string> {
  const { stdout } = await run("niri", ["msg", ...args]);
  return stdout;
}

function projectNumber(window: NiriWindow): number | undefined {
  if (window.app_id !== "jetbrains-idea" || !window.title) {
    return undefined;
  }
  const project = window.title.split(" – ")[0].trim();
  const digits = /(\d+)$/.exec(project)?.[1];
  return digits === undefined ? undefined : Number.parseInt(digits, 10);
}

function minDefined(a: number | undefined, b: number | undefined) {
  if (a === undefined) return b;
  if (b === undefined) return a;
  return Math.min(a, b);
}

function columnsByWorkspace(windows: NiriWindow[]): Column[][] {
  const workspaces = new Map<number, Map<number, Column>>();
  for (const window of windows) {
    const position = window.layout.pos_in_scrolling_layout;
    if (window.workspace_id === null || position === null) continue;

    const columns =
      workspaces.get(window.workspace_id) ?? new Map<number, Column>();
    workspaces.set(window.workspace_id, columns);

    const [columnIndex, tileIndex] = position;
    const column = columns.get(columnIndex);
    const number = projectNumber(window);
    if (!column) {
      columns.set(columnIndex, { windowId: window.id, projectNumber: number });
    } else {
      column.projectNumber = minDefined(column.projectNumber, number);
      if (tileIndex === 1) column.windowId = window.id;
    }
  }

  return [...workspaces.values()].map((columns) =>
    [...columns.entries()]
      .sort(([a], [b]) => a - b)
      .map(([, column]) => column),
  );
}

function interleave<T>(primary: T[], secondary: T[]): T[] {
  const length = Math.max(primary.length, secondary.length);
  return Array.from({ length }, (_, i) => [primary[i], secondary[i]])
    .flat()
    .filter((item): item is T => item !== undefined);
}

function targetOrder(columns: Column[]): Column[] {
  const projects = columns
    .filter((column) => column.projectNumber !== undefined)
    .sort((a, b) => a.projectNumber! - b.projectNumber!);
  const others = columns.filter((column) => column.projectNumber === undefined);
  return interleave(projects, others);
}

async function arrange(columns: Column[]): Promise<number> {
  const current = [...columns];
  let moves = 0;
  for (const [index, column] of targetOrder(columns).entries()) {
    const from = current.indexOf(column);
    if (from === index) continue;

    await niri("action", "focus-window", "--id", String(column.windowId));
    await niri("action", "move-column-to-index", String(index + 1));
    current.splice(from, 1);
    current.splice(index, 0, column);
    moves++;
  }
  return moves;
}

export default async function SortIdeaWindows() {
  try {
    const windows: NiriWindow[] = JSON.parse(await niri("-j", "windows"));
    const focused = windows.find((window) => window.is_focused);

    let moves = 0;
    for (const columns of columnsByWorkspace(windows)) {
      moves += await arrange(columns);
    }

    if (focused && moves > 0) {
      await niri("action", "focus-window", "--id", String(focused.id));
    }

    await showToast({
      style: Toast.Style.Success,
      title:
        moves > 0
          ? `Moved ${moves} column${moves === 1 ? "" : "s"}`
          : "IDEA windows already sorted",
    });
  } catch (error) {
    await showToast({
      style: Toast.Style.Failure,
      title: "Failed to sort IDEA windows",
      message: error instanceof Error ? error.message : String(error),
    });
  }
}
