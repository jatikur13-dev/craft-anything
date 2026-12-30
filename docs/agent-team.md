# Agent teams in Craft Anything

An optional build workflow for **new** Craft projects. Single builder stays the default. The workflow uses the local coding agents in Settings → AI. There is no external scheduler, daemon, shared subscription or separate account database.

## Using a team

1. Sign in to the Claude Code and Codex apps separately. Enable their entries and use **Check** in Settings → AI. A named Claude profile can set its own Claude Code folder. Craft verifies subscription billing for the two selected entries before dispatch and stops on unknown billing.
2. Choose **New project workflow → Agent team**, then select a Claude Code **Coordinator**. In Make select **Built by → Codex** or a local Claude Code entry. Start a new project with a dedicated app/ folder. Editing an existing source folder in place keeps the original workflow.
3. Use **Pause**, wait for the running turn to stop, then choose **Settings → AI → Project builder** or **Project coordinator**. Select an enabled profile and continue the same project. A changed coordinator must still be Claude Code. Choosing the same entry for both jobs uses the same subscription. Separate turns enforce the role boundary in the response protocol.
4. Keep the project folder intact. A project with team memory cannot silently start as a solo build. When moving a folder to another local profile, reconnect the team and check both selections. Keep the original study mode.

The role picker does not provision accounts or allocate additional quota. Claude and Codex use their own signed-in clients. Each selected provider receives its assigned context. Use trusted inputs you can share with those providers.

## Shared working methods

New team orders include graphify and ponytail in addition to role skills. Use the existing host-approved team-skills.json catalogue to pin reviewed excerpts from local SKILL.md files. There is no network installer. Old pending orders keep their original receipt. Later orders can use the built-in guides when their previously pinned catalogue lacks these entries.

Each order projects saved tasks, approvals, checkpoints, decisions and recent lessons into graph.json. GRAPH.md points back to the supporting records. The graph presents up to eight pending tasks, twelve recent approvals, eight decisions and the latest lesson per role. Read index.json for the complete plan. Skill receipts include both graph files. A changed graph fails verification.

For local queries set CRAFT_GRAPHIFY in the launching process to the absolute path of a trusted Graphify executable. Craft runs a fixed query on a temporary copy. Commands in the project are never used to configure it. If unset, Craft provides a local projection. A configured query that fails stops order creation. The ponytail skill is a working method. Each role must describe the smallest relevant change or observation and its check.

## Game measurements in bytes

Use game-inspect with --deep, --mechanics and --concepts followed by an absolute file path. The game decoder is separate from the app decoder. One query per line, 1 to 320 ASCII identifiers of 3 to 96 characters. Letters are case folded and underscores ignored. No target execution. The command writes EVIDENCE.md for readers and concepts.json version 2 for tools. The brief BYTE_PROFILE record summarizes coverage.

The scanner checks up to 16 MiB of selected mapped data. At most 24 previously unowned candidates may gain function boundaries in the temporary database before decompilation. Static evidence includes direct targets up to depth two with at most 24 shown per profile, 256 attempts, three seconds per attempt or twelve for functions of 8 KiB and above, 16 KiB per function and a 110-second profiling deadline. A missing profile is unknown. ID numbers are local to one export.

| Row | Positional fields |
|---|---|
| term | Zero-based query, hits, aligned pointer slots, code references, name stores, registrations |
| span | Query, ASCII count and bytes, UTF-16LE count and bytes, excluding terminators |
| bind | Query, F ID, spacing between fields in bytes |
| recovery | F ID, outcome 1 created, 2 already owned, 3 budget exhausted, 4 no boundary |
| fn, child, leaf | F or H ID, P-code operations, loads, stores, branches, indirect calls, float arithmetic, float comparisons, value returns, returns from calls, stores from arithmetic, then unique H targets. An ID followed by a single zero denotes an unavailable profile. |
| miss | Depth, ID, reason (1 no boundary, 2 size, 3 attempts, 4 deadline, 5 timeout, 6 no high P-code) |
| size | Depth, ID, mapped body bytes, instruction count, instruction bytes, LOAD and STORE operand byte totals, direct CALL sites, unique destinations |
| detail | Depth, ID, add, subtract, multiply, divide, square root, sum from product, square, comparison, absolute value, branch inputs from call, load, comparison and mask, returns zero, one and other, stores from call, read and integer change, squared differences, sums of two and three squares, comparisons with sums |
| levels | Selected second-level rows, total H IDs assigned including referenced-only destinations |
| done | Query count, scanned bytes, root count, first-level count |

Depth zero uses F IDs. Depths one and two share H IDs. File size, mapped body size and summed operand widths describe different things. Do not infer runtime traffic, time intervals, hit volumes or damage values from counts.

## Full game inventory over multiple runs

Use the local CLI against one authorized EXE. The concept probe still works independently. It follows selected labels and call targets. The game walk enumerates the saved Ghidra function manager instead. It never starts the target, uses a remote model or writes to the source EXE.

~~~text
craft-anything-cli --deep --json game-walk <absolute-game.exe> --out <absolute-new-folder> --limit 257
craft-anything-cli --deep --json game-walk <same-game.exe> --out <same-folder> --status
craft-anything-cli --deep --json game-walk <same-game.exe> --out <same-folder> --all
~~~

Use a local disk supporting hard links, a dedicated new folder and the same Ghidra installation on resume. With no option the limit is 1024 new records. A zero limit prepares the database only. Each worker stops after its limit, the end of the inventory, or roughly one hour of profiling. Repeat --all on the same folder while remaining or supplement_pending is positive. finished describes inventory coverage. At the end of --all, Craft revisits only profiles with status 3 or 4 that lack a separate record. Timeouts get one longer decompilation attempt (30 seconds). Remaining gaps get instruction-level P-code counts. A later --all resumes missing records without decompiling the completed range again. --status only validates committed files and the input hash. Checkpoint files do not require a live agent. This is separate from the project's .craft-team memory.

The first run imports a copy, disables the same high-cost global passes as the concept scanner and requires successful analysis. The private/ directory holds a local Ghidra database containing original program material. Keep it local. Only resume databases created by your own Craft sessions. Do not import a checkpoint directory from another party. A new EXE or incompatible database needs a new folder. Do not use game-pack on the database. Keep the source EXE available for verification.

An inventory key ties walk1 records to the input SHA-256, counts and an ordered digest of function boundaries. Internal entries precede external entries. All IDs are one-based and local to this inventory. They have no direct correspondence to the F and H identifiers from the concept scanner. Ghidra reopens the saved database read-only with auto-analysis disabled. Iterating and checking the inventory does not decompile completed functions.

One writer at a time publishes flushed batches of up to 128 measurements by hard link. The CSV filename carries the first ID and the payload SHA-256. Craft checks file hashes, order, identity, dimensions and call targets. These are consistency checks, not authentication. A stopped run can repeat the uncommitted tail. An interrupted first import may require restarting the import. Keep the full checkpoint folder intact. A missing tail cannot be recovered from files no longer present.

The first batch line contains walk1, total entries, internal entries, input digest and inventory digest. Each remaining line has the following columns in order.

| Fields (one-based) | Measurements |
|---|---|
| 1–5 | Function ID, kind (0 internal, 1 thunk, 2 external), mapped body bytes, instruction count and instruction bytes |
| 6–9 | Conditional jumps, direct calls, computed calls and terminal instruction count |
| 10 | Outcome (0 high P-code available, 1 external, 2 no instructions, 3 timeout, 4 no high P-code) |
| 11–19 | High P-code operations, LOAD count, LOAD bytes, STORE count, STORE bytes, conditional branches, direct calls, computed calls and returns |
| 20–25 | Floating-point adds, subtractions, multiplications, divisions, square roots and comparisons |
| 26–30 | Integer arithmetic, integer comparisons, bitwise operations, MULTIEQUAL and CAST |
| 31 | Space-separated sorted unique IDs for directly resolved call destinations |

The optional supplements/ files use the same filename digest and key, with an extra1 header. Each contains the ID, level (0 recovered high P-code, 1 raw instruction P-code) and 20 measurements corresponding to columns 11–30. These measurements preserve the original diagnostics. high_pcode includes recovered_high. Use supplement_added to distinguish new supplements from new inventory entries.

Treat fields 11–30 as unavailable whenever field 10 is nonzero. Each decompilation is limited to 3 seconds, or 12 seconds starting at 8192 mapped bytes. Structural measurements remain available after a decompilation timeout. Call edges omit unresolved, indirect and tail calls. Totals count static operations per function. They do not measure runtime traffic. A finished walk classifies every entry Ghidra discovered. It does not guarantee recovery of every possible function, source code, gameplay meaning or runtime behavior.

## Encrypted exports

Use the local CLI with a dedicated private stdin pipe carrying a strong passphrase of 16 to 1024 bytes. Do not use a command argument, shell history, an environment variable or an agent prompt to carry the passphrase. The commands below show argument shapes only.

~~~text
game-pack --kind memory <absolute-evidence-or-.craft-team-folder> --out <new-package>
game-pack --kind assets <absolute-asset-folder> --out <new-package>
game-pack --kind assets --unpack <absolute-package> --out <new-folder>
rebuild --unattended --seal-assets <absolute-asset-folder> <new-package> ...
~~~

Use the matching kind to restore. The build option reads the passphrase before agents run and exports only after a successful, unpaused build. Keep the destination outside the source. Inputs remain unchanged. Keep a separate backup and retain the passphrase. There is no recovery service or embedded runtime key. Distribution and runtime asset access remain application responsibilities.

Memory snapshots include saved team state and its evidence. They exclude the app, source material and account configuration outside that folder. Pause writers first. The CLI takes the team writer lock while exporting. Asset exports accept dedicated media and model folders. Node review sources (.js, .cjs and .mjs) are allowed only directly inside a 24-hex-ID turn folder and never executed on restore. Team restores recreate reference/ and turns/ even if empty. Other empty directories are omitted. Restore .craft-team beside the matching app/ in a separate project copy. The memory package does not include the app or its inputs. The package is bounded to 4096 files and 128 MiB of framed plaintext. Reject links, reparse points, ambiguous paths and duplicate names. Use a new destination. Authentication and validation precede extraction. An I/O error during extraction can leave a partial new directory.

CRAFTPK1 uses ring AES-256-GCM with a fresh random 16-byte salt and 12-byte nonce per package. A 32-byte key is derived by PBKDF2-HMAC-SHA256 at 600,000 iterations. The authenticated header contains the eight-byte format identifier, one type byte, salt and nonce. The encrypted body holds repeated little-endian name length (u16), data length (u32), relative UTF-8 name and contents, followed by a 16-byte authentication tag. This is a local archive format, with no independent security review.

## CLI

Use the profiles already configured in Craft. The input path must be absolute. The hyphen means a project from a brief, without a target program.

```powershell
craft-anything-cli rebuild --team --lead "Claude Code" --backend "Codex" --game-ux --clean-room --project-folder "D:\Games\Beacon" - "Make an original harbor timing game in plain HTML with keyboard and tap."
craft-anything-cli rebuild --team --lead "Claude Code" --backend "Claude Code" --clean-room --continue-in "D:\Games\Beacon" --resume - "Continue"
```

The optional `--pause-at-checkpoint` stops after a saved checkpoint. It uses the regular paused result. A provider interruption can leave partial files. Reopening preserves the queue and directs the new builder to inspect progress and verify existing work before making changes. A missing or stale reply cannot approve a task.

## Coordinator standby

Choose a local Claude Code coordinator and a local Codex builder. Enable **Codex coordinator standby** in the team settings, or pass --standby-codex on CLI builds and resumes. This uses the selected Codex profile and its subscription for distinct builder and coordinator conversations. Both roles may use the same model and account. The default is off.

The native adapter must report an exhausted plan or an explicit context error. Temporary throttling, authentication errors, unknown errors, refusals, user cancellations and errors from a builder do not initiate a transfer. Direct error strings in project files never initiate a transfer.

Craft checks the unchanged application and skill packet, retires the interrupted ticket, saves the progress note and current review candidate, and issues a fresh order at the same stage. It records where the switch occurred and keeps the queue, decisions, skill versions and prior role lessons. A complete reply already on disk is validated first. Only one switch is allowed per plan. After a restart the same Codex profile and consent are required. A fresh follow-up after completion starts with Claude again. Twelve completed turns still form a batch. Use Continue at a batch boundary. The standby cannot restore work that never reached the project folder.

## Local game format inventory

Use the fork CLI with an authorized local EXE up to 256 MiB. Use absolute paths and choose a new evidence folder. Configure Ghidra and Java in the Craft settings. The first command only imports a temporary copy in Ghidra's read-only loader mode. It checks hashes and publishes fixed-format metadata to the selected folder. It does not launch the game, recover assets or disassemble the program. The second command uses only the resulting summary in a new team project. It pauses after the decoder report, before planning.

~~~powershell
craft-anything-cli --deep --json game-inspect "D:\Games\Beacon\Beacon.exe" --out "D:\Reports\Beacon1"
craft-anything-cli rebuild --team --lead "Claude Code" --backend Codex --clean-room --pause-after-decode --game-reference "D:\Reports\Beacon1" --project-folder "D:\Tests\Beacon1" - "Review package, layout and media records. Separate observations from assumptions."
~~~

The three records describe the file and processor, mapped data sizes, and selected multimedia library names. These do not establish actual RAM consumption, active features, modification status or origin.

### Study engine relationships and game behaviour

Use the native CLI for this mode. The existing Make screen still takes a single reference. Use new, local folders for both outputs. Example with a trusted game and two local recordings

~~~powershell
craft-anything-cli --deep --json game-inspect --systems "D:\Games\Beacon\Beacon.exe" --out "D:\Reports\Beacon2"
craft-anything-cli rebuild --team --unattended --lead "Claude Code" --backend Codex --clean-room --pause-after-analysis --pause-at-checkpoint --game-reference "D:\Reports\Beacon2" --game-clip "D:\Clips\block.webm" --game-clip "D:\Clips\jump.mp4" --project-folder "D:\Tests\Beacon2" - "Read only the supplied evidence and every image sheet. Describe observed defence, anticipation, contact, recovery and camera motion. Distinguish hypotheses. Submit observations and stop before planning."
craft-anything-cli --json --project "D:\Tests\Beacon2" game-report
~~~

* With --systems the loader runs Ghidra fast analysis on a temporary copy, with a 90-second analysis budget and a JVM heap cap of 5 GiB by default, then collects subsystem counts. To change the analysis budget set CRAFT_GAME_ANALYSIS_SECONDS to an integer from 30 to 600. A longer run can exhaust available memory. This mode omits processor-wide constant reference analysis to reserve heap for the reference walk. Indirect references may be missing. The CLI requires all nine records. See system-counts.json for every reported pair. A timeout is marked partial. Counts can vary with coverage. Other labels in initialized, non-executable .data and .rdata (up to 16 MiB combined, ASCII and aligned UTF-16LE) are matched against the same fixed vocabulary. The extra field is included in column one. A code site is a distinct referring instruction within a recognized function, including one level through import data. Edges count distinct source functions calling a tagged destination function. Topics can overlap. Names, diagnostics, libraries and missing symbols can cause false positives and negatives. No game is launched.
* Supply one to six distinct trusted local MP4, MOV, MKV or WebM clips, each up to 128 MiB and 30 seconds with 16 to 1,800 strictly increasing presentation timestamps. Use FFmpeg and ffprobe on PATH. Craft generates two grids per clip. The first samples the entire clip. The second shows 16 consecutive frames around sustained grayscale change measured with a five-frame median. It can select a camera move or cut. This detector does not measure contact or animation speed.
* The selected agent must support reading PNGs. The analyst writes two to five observations per grid. Each item has sheet, cell (1 to 16 in reading order) and observation. Craft resolves the actual source frame index and presentation timestamp from the pinned manifest. Clocks are per clip. Multiple sheets may show the same frame. Clip labels and timestamps cannot establish success windows, input, internal state, or identity of a particular executable.
* The native coordinator stops after saving the analyst report. A paused exit is expected. Verify the saved phase and both specialists with game-report. The command reads project memory, checks references and the accepted timeline digest, and does not start a provider. Keep the analysis project and .game-input together. When using cloud-backed agent CLIs, use only material cleared for that provider. A working local subscription session may still count against plan usage.

### Focused mechanics checks

For an authorized Windows game use the fork CLI with a fresh output folder. No game process or desktop is needed.

~~~powershell
craft-anything-cli --deep --json game-inspect --mechanics "D:\Games\Beacon\Beacon.exe" --out "D:\Reports\BeaconFocus"
craft-anything-cli rebuild --team --lead "Claude Code" --backend Codex --clean-room --pause-after-decode --unattended --rounds 0 --game-reference "D:\Reports\BeaconFocus" --project-folder "D:\Tests\BeaconFocus" - "Read EVIDENCE.md and craft-index.json. Cite all evidence IDs. Separate calls from shared names. Assess combat and animation, hit volumes, damage and parry. Leave unbound values unknown. Stop after the report."
craft-anything-cli --json --project "D:\Tests\BeaconFocus" game-report
~~~

`--mechanics` includes the subsystem pass. The native coordinator gives the decoder structured evidence. A paused exit is expected when the saved report is accepted. Use the last command to verify the saved decoder report. Agent subscriptions may consume plan quota.

Read the counters in system-counts.json together with EVIDENCE.md. The decoder must cite every uppercase Ghidra evidence ID as a separate word, including sections with no matches. The check verifies coverage of identifiers only. Review the interpretation separately.

NARRATIVE groups mission and quest markers, progress and chapters. DIALOGUE groups conversations, cinematic scenes, speaker metadata and subtitles. Their focus and pair columns follow the same rules as combat. Terms can overlap, for example a quest state contributes to both quests and progress. Menu text and diagnostic labels can match. Counts alone cannot establish dialogue content, identities, event order, NPC decisions or branching.

For a regression check on a local fixture, keep references to the five literal strings `questId`, `saveGame`, `requestId`, `transmissionId` and `permissionState` in one function and have it call a second function that references `dialogue`. Inspect the compiled fixture with the same command. The first field of focus_quest and focus_progress should each be 1. The fourth field of pair_quest_dialogue should be 1 when the compiler preserves the direct call.

* focus records contain matching data labels, referring code sites, referring functions, sites inspected, sites followed by a direct call and site count for the most common following target. The lookahead follows up to eight sequential instructions and stops at control transfers. Each group checks at most 4,096 sites. A common target might register names or log events.
* pair records have nine columns. First are functions tagged both ways, instruction sites tagged both ways, and distinct shared targets of nearby calls. The remaining six use A-only and B-only endpoints. Columns four and five count source functions calling across groups in each direction. Columns six and seven count distinct intermediaries on directed paths of two calls. The final two count common callers and common callees. For these four counts the middle function belongs to neither group. Counts rely on resolved functions, so indirect dispatch may be absent.
* flow_scope reports the candidate pool, functions over 32 KiB, attempts and successful high P-code results. Up to 24 functions are selected from the focus groups, with a four-second limit per decompilation and a 45-second scheduling budget. No source text is exported. Each flow group counts studied functions and three immediate data dependencies. A multiply feeding an add or subtract, a subtraction feeding an ordered comparison, or two floating point products feeding a sum are common in many domains. No operand is automatically assigned a gameplay meaning.
* setting fields contain only allowlisted nonnegative decimal assignments stored as thousandths, with at most 16 distinct values per parameter. EVIDENCE.md converts them back into the units encoded in each key. A single exact text pattern for a base damage product is counted separately. Absence leaves the corresponding question open. Embedded text alone cannot show whether a value is active or interpreted in a different unit.

When a parry-tagged function exceeds the high P-code limit, REGISTRY measures its call concentration and common x86 floating-point instructions, across up to 150,000 instructions. CLUSTER counts how many such functions are tagged for other groups, and following calls to targets also observed after a parry reference. The registration hypothesis competes with dispatch, logging, lookup and other shared services. Proximity cannot distinguish them.

LOCALITY checks up to 512 sites per topic in windows up to 12 instructions. Nearby arithmetic, ordered comparisons and conditional branches stop at the first control transfer. Writable memory targets can also be seen after a single call. Table matches are exact aligned 64-bit little-endian absolute pointers to the beginning of known labels in up to 16 MiB of initialized data. Counted readers are resolved reads, excluding the initial group for nearby writes. Limits include 2,048 pointer slots per topic and 512 references per slot. Relative or indexed references, table-base reads, aliases and file-driven data may not resolve. Nearby writes are hypotheses only.

No time in the diagnostic budget represents a timing window in the game. Comparing a proof fixture to a real binary never transfers its constants. Data-driven, inlined, table-based or externally configured behaviour can remain invisible even when the fast pass finishes.

## Project records

| Path relative to the project | Contents |
| --- | --- |
| `.craft-team/memory/versions/` | Ordered snapshots of the queue, approved work, decisions, stage, lessons and last handoff. A writer lock serializes team updates. |
| `.craft-team/memory/agents/<role>/` | Editable SOUL.md and per-turn notes. The initial roles are decoder-claude, analyst-claude, lead-claude, build-codex, build-claude and qa-claude. A transfer adds Codex coordinator roles with their own SOUL files and journals. Profiles of the same role share these lessons. |
| `.craft-team/turns/<id>/` | ORDER.md, SKILLS.md, LESSONS.md, CHECKPOINT.md, index.json with the full queue, craft.json, optional progress.md, observations and the agent reply. |
| `.craft-team/reference/` | Pinned reference records. The end of an original request longer than the compact goal is preserved in owner-goal.txt. |
| `.game-input/` | Local samples, exported assets and manifest. |
| `app/` | Working implementation. |

The lead breaks work into 1–32 tasks. A builder submits evidence, requests a split or saves a checkpoint. Only the lead can replace the current task with smaller steps and approve a candidate. The final child retains the parent's acceptance criteria. A new order contains recent context and pointers to the full record. After 12 turns a run stops for continuation. The memory is local to one project. It does not train a model, recover an unrecorded thought or guarantee an agent cannot repeat work. Keep backups. File metadata checks detect many edits, but the role contract is not a filesystem sandbox.

## Automatic skills

Settings → AI → Agent team → Automatic skills describes the dispatch rules. The activity feed names the assigned skills. The command below checks the saved catalogue digest and prints role and task counts without dispatching a provider.

~~~powershell
craft-anything-cli --project "D:\Games\Beacon" team-skills
~~~

| Turn | Selection |
| --- | --- |
| Decoder | A Ghidra operation or binary_layout in an exported Craft evidence bundle selects ghidra, leanrea and reverse-engineer-anything. This turn reviews supplied findings. No executable is launched. |
| Gameplay analyst | Sampled video selects ffmpeg-skill and video-to-game-understanding. Design data selects the latter. A recorded case selects rea-games. |
| Coordinator | Uses both reports when present. Plans and splits tasks with up to five additional IDs from the supplied list. |
| Builder | Applies builder-progress, game guidance for game UX projects and recognized engine guidance. UI, interaction and replay criteria add checks. Splitting a task retains its requested skills. |
| QA | The coordinator reviews in a separate role with UI and UX inspectors and the relevant task guidance. |

Craft supplies short built-in guides. An optional trusted team-skills.json beside the local config.toml can include approved lines of installed skill documents. Only reviewed excerpts enter the agent context. The file maps a supported ID to a record with an absolute local file, the full file SHA-256 digest, and inclusive, one-based line ranges. Use only material you may share with your agents. No scripts, services or extensions are installed by the skill selector.

~~~json
{
  "builder-progress": {
    "file": "D:\\Skills\\builder-progress\\SKILL.md",
    "sha256": "<64 hex digits>",
    "lines": [[8, 12]]
  }
}
~~~

A new team pins the catalogue in .craft-team/memory/skill-catalog.json. A changed source fails initialization until reviewed. Resuming uses the pinned copy even if the local original changes. A changed pinned copy fails verification. Each reply needs the receipt from its own SKILLS.md and a short account of how every assigned skill was applied. This checks the handoff protocol. Actual behavior still needs separate tests.

New imports store expected replay state hashes and supply inputs and tape to the agents. The original recording remains at the selected source. Older projects may still contain recorded states. Keep original data outside the project. Agent filesystem access depends on the local clients.

## Game inputs and checks

In Make, use the optional **Game reference** field when Craft identifies a game. The CLI equivalent is `--game-reference` on a new team project. This automatically requests final UX observations.

- Point to an MP4, MOV, MKV or WebM clip, or a folder containing one video named video with one of those extensions. FFprobe inspects the clip and FFmpeg samples at most 12 PNG frames. No audio transcription or mesh recovery occurs. Optional host configuration `CRAFT_RECREATE_AAA` points to a trusted checkout of [Recreate-AAA](https://github.com/Recreate-AAA/Recreate-AAA) for its Python timestamp planner. Leave it unset for the built-in sampler.
- A folder can contain GAMEPLAY.md, EVIDENCE.md, craft-evidence.json and game_design.json. Design validation checks requirement identifiers, referenced evidence and ordered control bindings. Observations and design guesses remain separate. Frame interpretation depends on the selected agent's image tools.
- For exported art, supply game-assets.json containing `["cat.glb","harbor.png"]` and put those two files in an assets subfolder. Only listed PNG and embedded GLB 2.0 exports are staged. Use simple names, 16 items maximum, up to 32 MiB each and 128 MiB total. Headers and resource references are checked. Only use trusted exports. The agents decide how to use them in the game.
- A [rea-games](https://github.com/erkamyaman/rea-games) style case.json supplies inputs, tape and trace. The order carries the inputs without the expected trace. The builder runs a local test to supply observed.json with trace and tapeUsed. Craft compares the trace and random consumption before review. It does not run unknown code from a recording.
- The last game submission needs ux.json with a positive integer budget_ms and chronological events. Each event records action, input_ms, feedback_ms, expected and reached. Both state fields must be strings. A missing response, a mismatch or an over-budget response blocks approval. Report synthetic timings separately from device measurements.

## Reading a saved game graph

After completing the walk and its supplementary pass, use the same local directory.
The game need not be running. The first command needs the original private Ghidra project.
Do not publish the project, checkpoints, or local reports.

```text
craft-anything-cli --deep --json game-meaning <walk-folder> --limit 257
craft-anything-cli --deep --json game-meaning <walk-folder> --all --data-flow
craft-anything-cli --deep --json game-meaning <walk-folder> --status
craft-anything-cli --deep --json game-meaning <walk-folder> --id G00001 --language id
```

The first pass uses a read-only Ghidra project to collect hints for the whole graph.
The limit applies to new explanations. The default is 1,024 entries per invocation.
Each flushed group of at most 128 entries is published separately in `meaning-v1`.
A source fingerprint includes the ordered inventory, profiles and supplemental measurements.
A change invalidates the explanations. Preserve the old folder and create a new walk for a changed input.
The graph is bounded at 250,000 nodes and eight million direct edges. Files with unsupported sizes fail explicitly.
A lookup reads stored groups, even when the selected target is outside the current batch.
The requested record must already be covered. A lookup or status check does not start Ghidra or an AI provider.

- `id` is an ordinal scoped to this inventory. `db_id` belongs to the saved Ghidra database.
- `calls` and `callers` describe unique, resolved direct call pairs. Indirect sites have a count.
  `jumps`, `thunk`, and `imports` represent distinct kinds of reference and have their own reverse lists.
  An import reference may pass through an import table and does not imply execution.
- `role` describes an observed operation or control pattern. `action` is a narrow instruction idiom or
  an import category. Topic hints come from references to tagged labels or symbols. A neighbour's tag
  never becomes the function's own tag. More than three tags trigger a mixed-topic caution.
- `--data-flow` adds one cached read-only pass over instruction families and references to writable,
  non-executable storage. A candidate pair shares the same static location with one observed writer and
  up to 32 readers. Self links are dropped. Dynamic pointers, aliases, call order, and runtime causality
  remain unresolved. Backward branches can occur without loops.
- `finished` means the ordinal range is covered. A reported unknown or external entry remains unresolved.
  No source identifiers, game rules, hit timing or character actions are inferred from counts alone.

## Indonesian replies

Choose Settings → General → Language → Bahasa Indonesia. Common labels, questions, the team settings
and the saved function explanations have Indonesian text. Untranslated UI labels fall back to English.
Chat, project questions and builder turns include the reply preference, including on a replacement agent.
The instruction preserves code, protocol values and the requested project language.
An external agent can still choose its own wording. Use `--language en` or `--language id` to override
the saved preference for a single function lookup. The CLI JSON field names remain stable.

## Focused checks

```text
cargo test --locked -p craft-anything-ai --lib coordination
cargo test --locked -p craft-anything-ai --lib local_video_reference -- --ignored
cargo test --locked -p craft-anything-ui-egui --test smoke coordination
cargo test --locked -p craft-anything-ui-egui --test smoke make_says_who_builds
cargo build --locked -p craft-anything -p craft-anything-cli
```

The UI smoke test uses stand-ins. A live subscription handoff is a separate, opt-in CLI experiment. The ignored video test uses a small synthetic pattern. No online content or generation API is needed for the local checks.
