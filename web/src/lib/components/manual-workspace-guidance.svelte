<script lang="ts">
	import { ChevronDown, ShieldCheck, Terminal } from '@lucide/svelte';
	import { Badge } from '#lib/components/ui/badge';
</script>

<details
	class="group rounded-lg border border-sky-500/40 bg-card text-card-foreground"
	data-testid="manual-workspace-guidance"
>
	<summary
		class="flex cursor-pointer list-none flex-wrap items-center justify-between gap-2 rounded-lg px-3 py-2.5 text-sm transition-colors hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:outline-none [&::-webkit-details-marker]:hidden"
	>
		<span class="flex min-w-0 items-start gap-2">
			<Terminal class="mt-0.5 size-4 shrink-0 text-sky-600 dark:text-sky-400" />
			<span class="min-w-0">
				<span class="font-medium">Manual workspace creation (operator CLI)</span>
				<span class="mt-0.5 block text-xs text-muted-foreground">
					Read-only Dashboard guidance: run preview and confirmed create yourself as the non-root
					workspace owner.
				</span>
			</span>
		</span>
		<span class="flex shrink-0 items-center gap-2">
			<Badge variant="outline" class="border-sky-500/40">Manual CLI · read-only Dashboard</Badge>
			<ChevronDown
				class="size-4 text-muted-foreground transition-transform group-open:rotate-180"
				aria-hidden="true"
			/>
		</span>
	</summary>

	<div class="space-y-4 border-t px-3 py-3 text-sm">
		<p class="text-muted-foreground">
			The Dashboard and API do not execute workspace creation, arbitrary shell commands, or
			browser-to-host actions. No executable creation endpoint or automatic fallback exists. Invoke
			the reviewed <code class="font-mono">moto-workspace-operator</code> binary directly as the existing
			non-root workspace owner (never root or via sudo).
		</p>

		<div class="grid gap-3 lg:grid-cols-2">
			<div class="space-y-2 rounded-md border bg-muted/30 p-3">
				<p class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
					1. Read-only preview
				</p>
				<pre
					class="overflow-x-auto rounded bg-background p-2 font-mono text-xs leading-relaxed"><code
						>/opt/moto-dev-center/current/bin/moto-workspace-operator preview \
  --project-path /canonical/project \
  --worktree-root /canonical/worktrees \
  --base-branch main \
  --new-branch feat/my-branch</code
					></pre>
				<p class="text-xs text-muted-foreground">
					Validates the canonical project, owner-owned worktree root, local base branch commit,
					branch collision/protected rules, and destination path without changing anything. Review
					the plan and copy its exact fingerprint. Add
					<code class="font-mono">--json</code> for structured output.
				</p>
			</div>
			<div class="space-y-2 rounded-md border bg-muted/30 p-3">
				<p class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
					2. Explicit confirmation
				</p>
				<pre
					class="overflow-x-auto rounded bg-background p-2 font-mono text-xs leading-relaxed"><code
						>/opt/moto-dev-center/current/bin/moto-workspace-operator create \
  --project-path /canonical/project \
  --worktree-root /canonical/worktrees \
  --base-branch main \
  --new-branch feat/my-branch \
  --expected-fingerprint fingerprint-from-preview \
  --confirm</code
					></pre>
				<p class="text-xs text-muted-foreground">
					Replace <code class="font-mono">fingerprint-from-preview</code> with the exact preview output.
					Creation revalidates immediately before the fixed non-force Git command and returns structured
					outcomes and manual recovery guidance.
				</p>
			</div>
		</div>

		<ul class="list-disc space-y-1 pl-5 text-xs text-muted-foreground">
			<li>
				No sudo, service accounts, ACL changes, chown, wildcard
				<code class="font-mono">safe.directory</code>, or global Git config changes.
			</li>
			<li>
				No shell, fetch, force, branch deletion, Workmux, tmux, container, dependency, Pi, or agent
				launch. Created files remain owned by the workspace owner for normal Git, Workmux, and
				DevContainer use.
			</li>
			<li>
				No automatic retry or cleanup. On failure or partial failure, inspect manually with
				<code class="font-mono">git worktree list</code> and
				<code class="font-mono">git branch --list</code>.
			</li>
			<li>
				Lifecycle monitoring, cleanup readiness, and tables remain read-only. Cleanup execution is
				deferred and unavailable.
			</li>
			<li>
				Dedicated executor/service-account/ACL automation is deferred future work and is not
				implemented or activated in this release.
			</li>
		</ul>

		<p class="flex items-start gap-2 text-xs text-muted-foreground">
			<ShieldCheck class="mt-0.5 size-3.5 shrink-0 text-sky-600 dark:text-sky-400" />
			<span>
				The release binary lives under the active release path shown above; it is not assumed to be
				on <code class="font-mono">PATH</code>. The CLI validates and previews locally; the
				Dashboard renders guidance and read-only metadata only.
			</span>
		</p>
	</div>
</details>
