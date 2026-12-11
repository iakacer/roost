// GitHub for a folder's repository (github.rs): this branch's pull request, the open pull requests
// and issues. Read through the GitHub CLI and its own login, every minute while the Git tab is
// on screen, and on Refresh.
import { ghRead, folderKey } from "./api";

export type User = { login: string };
export type Check = {
  __typename?: string;
  name?: string;
  context?: string;
  workflowName?: string;
  status?: string;
  conclusion?: string;
  state?: string;
  detailsUrl?: string;
  targetUrl?: string;
};
export type Label = { name: string; color: string };
export type PrItem = {
  number: number;
  title: string;
  author: User;
  headRefName: string;
  isDraft: boolean;
  reviewDecision: string;
  reviewRequests: { login?: string }[];
  statusCheckRollup: Check[];
  updatedAt: string;
  url: string;
};
export type IssueItem = { number: number; title: string; author: User; labels: Label[]; assignees: User[]; updatedAt: string; url: string };
export type BranchPr = { number: number; title: string; state: string; isDraft: boolean; url: string; reviewDecision: string; statusCheckRollup: Check[] };
export type Comment = { author: User; body: string; createdAt: string };
export type Review = { author: User; body: string; state: string; submittedAt: string };
export type Pr = BranchPr & {
  body: string;
  author: User;
  createdAt: string;
  headRefName: string;
  baseRefName: string;
  files: { path: string; additions: number; deletions: number }[];
  additions: number;
  deletions: number;
  comments: Comment[];
  reviews: Review[];
  labels: Label[];
};
export type Issue = { number: number; title: string; body: string; state: string; author: User; createdAt: string; url: string; labels: Label[]; assignees: User[]; comments: Comment[] };

export type CheckState = "pass" | "fail" | "wait" | "skip";
/** A check run or a status, as passed, failed, still going or skipped. */
export function checkState(c: Check): CheckState {
  if (c.status && c.status !== "COMPLETED") return "wait";
  const s = (c.conclusion || c.state || "").toUpperCase();
  if (s === "SUCCESS" || s === "NEUTRAL") return "pass";
  if (s === "SKIPPED" || s === "STALE") return "skip";
  if (!s || s === "PENDING" || s === "EXPECTED") return "wait";
  return "fail"; // FAILURE, ERROR, CANCELLED, TIMED_OUT, ACTION_REQUIRED
}
export function checkCounts(cs: Check[] | null | undefined) {
  const n = { pass: 0, fail: 0, wait: 0, skip: 0 };
  for (const c of cs ?? []) n[checkState(c)]++;
  return n;
}
/** One state for all checks: any failed, else any still going, else passed; "" without checks. */
export function checksOverall(cs: Check[] | null | undefined): CheckState | "" {
  const n = checkCounts(cs);
  return n.fail ? "fail" : n.wait ? "wait" : n.pass ? "pass" : "";
}
/** A label's colour, only when it is one (it comes from GitHub). */
export const labelColor = (c: string) => (/^[0-9a-f]{6}$/i.test(c) ? `#${c}` : "var(--fg-3)");

type GhState = "loading" | "ok" | "nogh" | "auth" | "norepo" | "error";

export class GitHub {
  state = $state<GhState>("loading");
  error = $state("");
  me = $state("");
  branch = $state<BranchPr | null>(null);
  prs = $state<PrItem[]>([]);
  issues = $state<IssueItem[]>([]);
  private busy = false;
  private last = 0;

  constructor(public cwd: string) {}

  /** At most once a minute, unless `force`. */
  async load(force = false) {
    if (this.busy || (!force && Date.now() - this.last < 60_000)) return;
    this.busy = true;
    try {
      await ghRead(this.cwd, "repo");
      if (!this.me) this.me = await ghRead<string>(this.cwd, "me").catch(() => "");
      const [b, p, i] = await Promise.all([
        ghRead<BranchPr>(this.cwd, "branch").catch((e) => (String(e) === "none" ? null : Promise.reject(e))),
        ghRead<PrItem[]>(this.cwd, "prs"),
        ghRead<IssueItem[]>(this.cwd, "issues"),
      ]);
      Object.assign(this, { branch: b, prs: p, issues: i, state: "ok", error: "" });
    } catch (e) {
      const s = String(e);
      this.state = s === "nogh" || s === "auth" || s === "norepo" ? s : "error";
      this.error = s;
    } finally {
      this.last = Date.now();
      this.busy = false;
    }
  }

  /** Whether this pull request waits for my review. */
  wantsMe(p: PrItem) {
    return !!this.me && p.reviewRequests.some((r) => r.login === this.me);
  }
}

const all: Record<string, GitHub> = {};
export const githubFor = (cwd: string) => (all[folderKey(cwd)] ??= new GitHub(cwd));
