import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  TOAST_DEFAULT_DURATION_MS,
  TOAST_MAX_VISIBLE,
  resolveToastDuration,
  toastKindLabel,
  type ToastKind,
} from "../web/src/lib/toast";

const repoRoot = path.resolve(import.meta.dir, "..");
const read = (relative: string) => fs.readFileSync(path.join(repoRoot, relative), "utf8");

const toastStoreSource = read("web/src/lib/toast.svelte.ts");
const toasterSource = read("web/src/lib/components/toaster.svelte");
const confirmDialogSource = read("web/src/lib/components/confirm-dialog.svelte");
const layoutSource = read("web/src/routes/+layout.svelte");
const tasksStoreSource = read("web/src/lib/tasks.svelte.ts");
const tasksPageSource = read("web/src/routes/tasks/+page.svelte");

describe("global toast notification support", () => {
  test("supports success, error, warning, and info with truthful durations and labels", () => {
    const kinds: ToastKind[] = ["success", "error", "warning", "info"];
    for (const kind of kinds) {
      expect(toastKindLabel(kind).length).toBeGreaterThan(0);
      expect(TOAST_DEFAULT_DURATION_MS[kind]).toBeGreaterThan(0);
      expect(resolveToastDuration(kind)).toBe(TOAST_DEFAULT_DURATION_MS[kind]);
    }
    expect(resolveToastDuration("warning", { durationMs: 123 })).toBe(123);
    expect(resolveToastDuration("error", { durationMs: null })).toBeNull();
    expect(TOAST_MAX_VISIBLE).toBeGreaterThan(0);
    expect(toastStoreSource).toContain("success(title:");
    expect(toastStoreSource).toContain("error(title:");
    expect(toastStoreSource).toContain("warning(title:");
    expect(toastStoreSource).toContain("info(title:");
    expect(toastStoreSource).toContain("dismiss(id: number)");
    expect(toastStoreSource).toContain("clear()");
    expect(toastStoreSource).toContain("SvelteMap");
    expect(toastStoreSource).toContain("this.toasts.length > TOAST_MAX_VISIBLE");
  });

  test("root layout mounts an accessible global toast region", () => {
    expect(layoutSource).toContain("import Toaster from '#lib/components/toaster.svelte'");
    expect(layoutSource).toContain("<Toaster />");
    expect(toasterSource).toContain('role="region"');
    expect(toasterSource).toContain('aria-label="Notifications"');
    expect(toasterSource).toContain('aria-live="polite"');
    expect(toasterSource).toContain("role={item.kind === 'error' ? 'alert' : 'status'}");
    expect(toasterSource).toContain('aria-atomic="true"');
    expect(toasterSource).toContain("toastKindLabel(item.kind)");
    expect(toasterSource).toContain("aria-label={`Dismiss ${Label.toLowerCase()} notification: ${item.title}`}");
    expect(toasterSource).toContain("toast.dismiss(item.id)");
    for (const icon of ["CheckCircle2", "CircleX", "TriangleAlert", "Info"]) {
      expect(toasterSource).toContain(icon);
    }
  });
});

describe("accessible confirmation dialogs", () => {
  test("uses a native modal dialog with labels, cancel handling, and destructive styling", () => {
    expect(confirmDialogSource).toContain("<dialog");
    expect(confirmDialogSource).toContain("showModal()");
    expect(confirmDialogSource).toContain("aria-labelledby={titleId}");
    expect(confirmDialogSource).toContain("aria-describedby={descriptionId}");
    expect(confirmDialogSource).toContain("oncancel={handleCancel}");
    expect(confirmDialogSource).toContain("event.preventDefault()");
    expect(confirmDialogSource).toContain("cancelLabel");
    expect(confirmDialogSource).toContain("confirmLabel");
    expect(confirmDialogSource).toContain("destructive ? 'destructive' : 'default'");
    expect(confirmDialogSource).toContain("oncancel?.()");
    expect(confirmDialogSource).toContain("onconfirm?.()");
  });

  test("Tasks page confirms archive and discarding conflict drafts with accessible dialogs", () => {
    expect(tasksPageSource).toContain("import ConfirmDialog from '#lib/components/confirm-dialog.svelte'");
    expect(tasksPageSource).toContain("onclick={requestArchive}");
    expect(tasksPageSource).not.toContain("onclick={archiveSelected}");
    expect(tasksPageSource).toContain('title="Archive this task?"');
    expect(tasksPageSource).toContain('title="Discard unsaved edits?"');
    expect(tasksPageSource).toContain("confirmLabel=\"Archive task\"");
    expect(tasksPageSource).toContain("confirmLabel=\"Discard edits and reload\"");
    expect(tasksPageSource).toContain("destructive");
    expect(tasksPageSource).toContain("archiveConfirmOpen");
    expect(tasksPageSource).toContain("discardConfirmOpen");
  });
});

describe("task operation notifications, polling isolation, and conflict drafts", () => {
  test("task mutations emit one toast per operation and background refresh emits none", () => {
    const refreshSection = tasksStoreSource.slice(
      tasksStoreSource.indexOf("async refresh("),
      tasksStoreSource.indexOf("async #mutate(")
    );
    expect(refreshSection.length).toBeGreaterThan(0);
    expect(refreshSection).not.toContain("toast.");

    expect(tasksStoreSource).toContain("toast.success('Task created'");
    expect(tasksStoreSource).toContain("toast.success('Task updated'");
    expect(tasksStoreSource).toContain("toast.success('Task status updated'");
    expect(tasksStoreSource).toContain("toast.success(");
    expect(tasksStoreSource).toContain("'Task archived'");
    expect(tasksStoreSource).toContain("'Task restored'");
    expect(tasksStoreSource).toContain("toast.warning(");
    expect(tasksStoreSource).toContain("'Task changed elsewhere'");
    expect(tasksStoreSource).toContain("toast.error('Task change failed'");
    expect((tasksStoreSource.match(/toast\.warning\(/g) ?? []).length).toBe(1);
    expect((tasksStoreSource.match(/toast\.error\('Task change failed'/g) ?? []).length).toBe(3);
    expect(tasksStoreSource).toContain("this.#recordApiError(apiError, true)");
  });

  test("conflicts preserve inline errors and unsaved edits with explicit resolution choices", () => {
    expect(tasksPageSource).toContain("Conflict: unsaved edits preserved");
    expect(tasksPageSource).toContain("Your draft fields remain in this form.");
    expect(tasksPageSource).toContain("Keep edits / use latest revision");
    expect(tasksPageSource).toContain("Discard edits / reload");
    expect(tasksPageSource).toContain("tasks.mutationError");
    expect(tasksPageSource).toContain('role="alert"');
    expect(tasksPageSource).toContain("function adoptLatestRevision()");
    expect(tasksPageSource).toContain("selectedTask = current;");
    expect(tasksPageSource).toContain("syncAiContext(current);");
    expect(tasksPageSource).toContain("tasks.clearConflict();");
    expect(tasksPageSource).toContain("function discardConflictAndReload()");
    expect(tasksPageSource).toContain("selectTask(current);");
    const adoptSection = tasksPageSource.slice(
      tasksPageSource.indexOf("function adoptLatestRevision"),
      tasksPageSource.indexOf("function requestDiscardConflict")
    );
    expect(adoptSection).not.toContain("selectTask(");
    const saveSection = tasksPageSource.slice(
      tasksPageSource.indexOf("async function saveEdits"),
      tasksPageSource.indexOf("async function changeStatus")
    );
    expect(saveSection).toContain("if (updated) {\n\t\t\tselectTask(updated);\n\t\t}");
    expect(saveSection).not.toContain("else");
  });
});
