# Phase 1: Desktop Assessment Workspace - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-11-02
**Phase:** 01-desktop-assessment-workspace
**Areas discussed:** Overview and drill-down; Progress and incomplete results; Desktop feel and installation; Game selection and startup
**Invocation:** `/gsd-discuss-phase 1`, dispatched inline from `/gsd-manager`

## Area Selection

**Question:** Which areas would you like to shape for the Desktop Assessment Workspace? Select all that matter to you.

| Option | Description | Selected |
|--------|-------------|----------|
| Game selection and startup | What appears when the app opens? How should games from different launchers be presented and assessments started? | ✓ |
| Overview and drill-down | What information should appear first? How should you move from a finding to its evidence without facing a wall of text? | ✓ |
| Progress and incomplete results | How should assessment progress, partial results, blocked runs, and recovery be presented? The core already distinguishes these states. | ✓ |
| Desktop feel and installation | What should the app look and feel like? How do you expect to install and launch it on your Linux desktop? | ✓ |

**User's choice:** All four areas, returned in the order overview, progress, desktop feel, game selection. Discussion followed that order.

## Overview and drill-down

### Starting view

**Question:** When an assessment finishes, which starting view would help you understand the setup most easily?

| Option | Description | Selected |
|--------|-------------|----------|
| Summary with grouped findings (Recommended) | A compact setup summary, findings grouped into readable sections, and visible coverage gaps. Open details only when needed. | ✓ |
| Setup map first | Start with the game, launcher, runner, graphics components, and system; explore each part and its associated findings. | |
| Detailed findings list | Start with compact, information-rich rows showing findings and their status; select a row to inspect its evidence. | |

**User's choice:** Summary with grouped findings (Recommended).

### Grouping

**Question:** How should the findings be grouped within that summary?

| Option | Description | Selected |
|--------|-------------|----------|
| By setup area (Recommended) | Sections for game settings, launcher, runner/compatibility, graphics components, and system/display. Each section shows its findings and coverage. | ✓ |
| By finding status | Group actual results such as conflicts, unclear findings, draft advice, and informational observations; show the affected setup area on each item. | |
| Status then setup area | Start with result-status groups, then organize their contents by the affected part of the setup. | |

**User's choice:** By setup area (Recommended).

### Detail navigation

**Question:** When you select a finding, how should its explanation and evidence open?

| Option | Description | Selected |
|--------|-------------|----------|
| Side-by-side details (Recommended) | Keep the grouped findings visible and show the selected finding in a detail pane, so you retain your place and context. | ✓ |
| Expand inline | Expand the finding directly in its section, with deeper evidence collapsed underneath. | |
| Separate detail page | Open a focused detail view; Back restores the previous section and scroll position. | |

**User's choice:** Side-by-side details (Recommended).

### Initial detail content

**Question:** What should be visible immediately in the finding's detail pane?

| Option | Description | Selected |
|--------|-------------|----------|
| Explanation plus key facts (Recommended) | A short explanation, affected setting, available value and origin, and any uncertainty. Expand source citations, version checks, and collection diagnostics. | ✓ |
| Explanation first | Start with plain-language meaning and uncertainty; reveal technical facts and evidence on demand. | |
| All details immediately | Show every available field, version, source, and diagnostic in the pane by default. | |

**User's choice:** Explanation plus key facts (Recommended).

### Area completion

**Question:** More questions about overview and drill-down, or move on? Remaining: progress and incomplete results; desktop feel and installation; game selection and startup.

| Option | Description | Selected |
|--------|-------------|----------|
| More questions | Refine the overview and detail experience further. | |
| Next area | Move to progress and incomplete results. | ✓ |

**User's choice:** Next area. The summary of the four choices was presented before this gate.

## Progress and incomplete results

### Running indication

**Question:** What would you like to see while an assessment is running?

| Option | Description | Selected |
|--------|-------------|----------|
| Named stages (Recommended) | A compact progress area showing the actual stage—such as checking the game, collecting evidence, or assessing results—with elapsed time. | ✓ |
| Minimal running indicator | A small spinner and short status message, keeping the workspace visually quiet. | |
| Detailed activity feed | A visible sequence of collection and assessment events, with more technical detail during the run. | |

**User's choice:** Named stages (Recommended).

### Partial results

**Question:** If an assessment produces usable findings but has missing or unsupported evidence, how should the result open?

| Option | Description | Selected |
|--------|-------------|----------|
| Report with gap summary (Recommended) | Show the findings with a clear Partial result banner, a short explanation, and gap indicators on the affected setup sections. | ✓ |
| Completion screen first | First show what completed and what is missing; an Open report action then takes you to the findings. | |
| Coverage-focused report | Open the report with a prominent coverage panel alongside the findings, giving gaps more space immediately. | |

**User's choice:** Report with gap summary (Recommended).

### Blocked-run recovery

**Question:** If assessment is blocked because the selected game is running, how should the app help you continue?

| Option | Description | Selected |
|--------|-------------|----------|
| Explain and retry (Recommended) | Show the reason and what to do next, with a Retry action when you are ready. | ✓ |
| Wait and offer retry | Watch for the game to exit, then show that assessment is available and offer Retry. | |

**User's choice:** Explain and retry (Recommended).

### Previous report continuity

**Question:** During the same session, if a new assessment fails or is aborted, what should happen to the previous completed report?

| Option | Description | Selected |
|--------|-------------|----------|
| Keep it clearly labeled (Recommended) | Keep the earlier report available, visibly label it as the previous result, and show the new attempt's outcome separately. | ✓ |
| Focus on current attempt | Replace the main report area with the latest attempt's status and any safely retained partial evidence. | |

**User's choice:** Keep it clearly labeled (Recommended).

### Area completion

**Question:** More questions about progress and incomplete results, or move on? Remaining: desktop feel and installation; game selection and startup.

| Option | Description | Selected |
|--------|-------------|----------|
| More questions | Refine progress, incomplete results, or recovery behavior. | |
| Next area | Move to desktop feel and installation. | ✓ |

**User's choice:** Next area. The summary of the four choices was presented before this gate.

## Desktop feel and installation

### Visual character

**Question:** Should the app have its own consistent visual style, or closely follow your Linux desktop's appearance?

| Option | Description | Selected |
|--------|-------------|----------|
| Tailored desktop workspace (Recommended) | A consistent, restrained design built around readable report panels and clear hierarchy across Linux desktop environments. | ✓ |
| System-native appearance | Favor the desktop's theme, familiar native controls, and standard application conventions wherever practical. | |

**User's choice:** Tailored desktop workspace (Recommended).

### Theme

**Question:** How should light and dark appearance work?

| Option | Description | Selected |
|--------|-------------|----------|
| System default with override (Recommended) | Follow the system preference initially, with an app setting for Light, Dark, or System. | ✓ |
| Dark only | Design and support a single dark appearance. | |
| Light only | Design and support a single light appearance. | |

**User's choice:** System default with override (Recommended).

### Density

**Question:** What information density should the desktop workspace use by default?

| Option | Description | Selected |
|--------|-------------|----------|
| Balanced readable density (Recommended) | Readable text, moderately compact finding rows, and clear section spacing; technical depth lives in the detail pane. | ✓ |
| Very compact workspace | Fit more findings and facts onscreen with tighter rows and spacing. | |
| Spacious overview | Use larger labels and more breathing room, showing fewer findings at once. | |

**User's choice:** Balanced readable density (Recommended).

### Installation and launch

**Question:** How do you expect to launch the first usable desktop version?

| Option | Description | Selected |
|--------|-------------|----------|
| Installed app with launcher (Recommended) | Install it locally and open it from your Linux application menu; keep the CLI available separately. | ✓ |
| Portable desktop app | Open a portable application file without a conventional installation. | |
| Run from the checkout | Build and launch it through the project's development command first; packaged installation can follow later. | |

**User's choice:** Installed app with launcher (Recommended).

### Area completion

**Question:** More questions about desktop feel and installation, or move on? Remaining: game selection and startup.

| Option | Description | Selected |
|--------|-------------|----------|
| More questions | Refine appearance or installation expectations. | |
| Next area | Move to game selection and startup. | ✓ |

**User's choice:** Next area. The summary of the four choices was presented before this gate.

## Game selection and startup

### Launch destination

**Question:** What should the app show when you launch it?

| Option | Description | Selected |
|--------|-------------|----------|
| Game library first (Recommended) | Discover available games and open the selection view, with each game's launcher visible. | ✓ |
| Last selected game | Restore the previous game selection when it still exists and open its workspace; keep the game library easy to reach. | |

**User's choice:** Game library first (Recommended).

### Library organization

**Question:** How should games from different launchers be organized in the library?

| Option | Description | Selected |
|--------|-------------|----------|
| Unified list (Recommended) | One list of discovered games, each clearly labeled with its launcher and installation identity. | ✓ |
| Grouped by launcher | One library view with separate sections for Steam, Faugus, Lutris, Heroic, and other supported sources. | |
| Launcher tabs | Choose a launcher first, then browse its games in a separate tab. | |

**User's choice:** Unified list (Recommended).

### Multiple installations

**Question:** If a game is discovered in more than one installation or launcher, how should those choices appear?

| Option | Description | Selected |
|--------|-------------|----------|
| Separate labeled entries (Recommended) | Keep each discovered installation independently selectable, with clear launcher and installation labels. | ✓ |
| Game with installation choices | Group matching game identities under one heading, then explicitly select the installation to assess. | |

**User's choice:** Separate labeled entries (Recommended).

### Assessment trigger

**Question:** After selecting a game, what should start its assessment?

| Option | Description | Selected |
|--------|-------------|----------|
| Explicit Assess button (Recommended) | Select the installation, confirm its identity in the workspace, then choose Assess. Selecting another game alone does not start a run. | ✓ |
| Assess on selection | Selecting a game immediately starts assessment and transitions into its progress view. | |

**User's choice:** Explicit Assess button (Recommended).

### Area completion

**Question:** More questions about game selection and startup, or finish this area? All four selected areas have now been covered.

| Option | Description | Selected |
|--------|-------------|----------|
| More questions | Refine game selection or startup behavior further. | |
| Next area | Finish this area and review the complete set of decisions. | ✓ |

**User's choice:** Next area. The summary of the four choices was presented before this gate.

## Final Review and Context Approval

The complete review summarized library/Assess behavior, grouped reports and side-by-side detail, progress/recovery/previous results, and desktop theme/density/installation. It explicitly left toolkit, core integration and packaging technology to research and planning.

**Question:** We've covered all four selected areas. Are any important choices still unclear?

| Option | Description | Selected |
|--------|-------------|----------|
| I'm ready for context | Write the Phase 1 context and discussion log, then return to the manager dashboard. | ✓ |
| Explore more gray areas | Discuss additional choices before recording the final context. | |

**User's choice:** I'm ready for context.

## Agent's Discretion

No specific UI toolkit, IPC mechanism or package format was selected. The user accepted the final review leaving those technical choices to research and planning within the captured desktop experience and existing project constraints. Detailed visual tokens, small-window adaptations and implementation/testing mechanisms remain builder choices.

## Deferred Ideas

None. No new out-of-phase feature was requested during this discussion.

## Execution Clarification — 2026-11-03

After the explicitly authorized Xvfb installation, the user paused execution to question its necessity and alignment with Wayland. The assistant explained that Xvfb provides a virtual X11 display for tests, while GTK supports native Wayland; no desktop application implementation had started.

**User's clarification:** “it is fine to have if it is only for validating x11 support, but wayland is the prefered way of driving the application.”

**Captured decision:** D-17 in `01-CONTEXT.md`: prefer native Wayland for the application and its primary verification path; retain Xvfb for separately identified X11 validation. X11 results cannot establish Wayland acceptance, and Xvfb is not an application runtime requirement. The existing dependency approvals remain valid.

## Native Testing Courtesy — 2026-11-03

**User's instruction:** “Opening the program as pleased is fine, but try to do it as little intrusive as possible. It’s annoying when using pcfor other things, that the windows pops up and steals focus. Specially when gaming.”

The active 01-04 executor was moved to the background and instructed to batch necessary Wayland tests, avoid intentional desktop activation and repeated launches, continue independent non-GUI/isolated-X11 work, and coordinate unavoidable visible/focus-sensitive verification. It reported no further host-window launches after that instruction and left its final host-Wayland replay explicitly pending. This operational preference is recorded in `01-CONTEXT.md` without altering the application's normal launch semantics or substituting X11 evidence for Wayland.

## Temporary Desktop Testing Window — 2026-11-04

On resuming the saved 01-05 Task 2 repair, the user selected **Continue quiet repair (Recommended)**, then clarified: “you dont have to be quiet for now, i will not use my pc for a while.”

This supplies current-session permission for necessary owned desktop/Wayland test windows while the user is away, after local verification is ready. Tests remain batched, owned windows are closed promptly, and the underlying privacy/cleanup/acceptance constraints remain. The standing nonintrusion preference resumes when the user returns to PC use, pauses work, or the session ends.
