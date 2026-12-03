# Names: the agreed vocabulary

V2 planning, 13 Nov 2026. Agreed by the user on 13 Nov. These names are the ones to use from now on; older documents keep their wording where they quote the user or record history, and carry a pointer to this file.

The user: "we haven't got things labeled effectively ... Harvester Combine, Tractor, these things are now becoming a little bit interchangeable, and I'm getting a little bit confused ... we need to agree on a string of names and relabel things. These labels need to also be marketable, so they need to be branding a product".

**Logo replaced (user, 25 Nov, via Packaging, verbatim):** "the new logo is the COMBINE logo. old harvesta logo is to be removed. use the new one everywhere." This supersedes the 18 Nov line below ("the logo stays"): the mark now used everywhere Harvesta shows one is the three-bar COMBINE mark (a rectangle with three horizontal bars; the user's VectorCraft exports, `reference/brand/pack`, square 28-550 px, black and white) — not a new mark, the user's own existing asset. The HARVESTA name stays as text/wordmark (the product is still Harvesta; only the pictorial mark changes). The user's own splash composites are not edited; if one still carries the old mark he is asked for a fresh export (the user's own images are used as given, never generated or traced). Build: DEV2 on branch `v1.1-logo-icons`, places tracked in `reference/requirements/specs/logo-places-2026-11-25.md` (Packaging/V1+ REQ's work; noted here for the name record only).

**Forage widened, Bloom set aside (user, 19 Nov, verbatim):** "Firstly, Forage and the full studio product will be the same thing, so there's no reason to separate them. Bloom will be a completely different thing in total, so don't generate anything from Serato Studio into Bloom. Leave Bloom aside for another project. Might be random to" (the message ends there). So **Forage** is no longer only "the sampler": it is the whole beat-making studio (sampler and pads, drum sequencer, scenes, song arrangement, mixer view), one product, with Serato Studio as its candidate base (the user has permission to integrate Studio code). **Bloom** stays the synthesizer's name but is a separate project, left aside for now, and takes nothing from Serato Studio.

**Renamed again (user, 18 Nov, via V3.0 planning; supersedes Granary and Farmhand):** the user made a lockup set (reference/brand/pack/1x and 2x, "COMBINE" over each name) and said, verbatim: "ive changed the names to what i want the products to be." The lockups read CONSOLE, AUDIOLINK, ENGINE, PACKMAN, ASSIST, DEVKIT, HARVESTA, BLOOM. So: Combine Link is **Combine AudioLink**; Combine Kit is **Combine DevKit**; the installer and updater (Hub, then Package Manager, then Granary) is **Combine PackMan**; Combine Farmhand goes back to **Combine Assist**. Unchanged: Combine Engine, Combine Console, Harvesta, Bloom; not on the lockups, so unchanged: Forage, Crate, Combine API. Logo, verbatim: "the logo stays." The lockups are all capitals; written AudioLink, PackMan, DevKit (user, 18 Nov: "AudioLink, PackMan and DevKit"). "Harvesta PRO" becomes plain "Harvesta" (user, 18 Nov: "drop"), from 1.1. Older "Link", "Kit", "Hub", "Package Manager", "Granary" and "Farmhand" mean these names.

**Renamed (user, 18 Nov, via V3.0 planning, verbatim):** "rename both, then do Crate". Asked: "keep the plain names, or rename those two?" with the proposals Granary (from Granary, Barn, Seedbank) and Farmhand (the 13 Nov alternative). So **Combine Package Manager** becomes **Combine Granary**, and **Combine Assist** becomes **Combine Farmhand**. Kept: Combine Engine, Kit, Link, Console, API. In older text "Package Manager" (and "Hub" before it) means Granary, and "Assist" means Farmhand; quotes and history keep their wording. Crate is under review in V3.0 planning.

**Named (user, 18 Nov, via V3.0 planning, verbatim):** "synth - bloom.     sampler - forage." So the synthesizer (V2-096) is **Bloom** and the sampler is **Forage**, both built on Combine. Chosen from harvest-theme shortlists (synth: Bloom, Kernel, Pollen, Sprout; sampler: Gleaner, Forage, Thresh, Grain).

**Renamed (user, 18 Nov, via V3.0 planning, verbatim):** "the COMBINE word was chosing as it brings 'merges' or integrates the other tools through the one engine. like a backbone.." then "yes drop pro.. until we have multiple versions." So the family is **Combine** (no "Pro") until there are several editions. Combine Engine, Link, Kit, Console and Package Manager stay as the backbone's parts; Harvesta, Crate and the synth keep their own names and are described as built on Combine. Older text that says "Combine Pro" means Combine; history lines keep the old name. Still open with the user: whether the published product name "Harvesta PRO" changes too.

**Renamed (user, 15 Nov, via V3.0 planning, verbatim):** "Combine hub needs a different name. Perhaps the combine installer." then "Call it the combine package manager and use it as such." So the installer and updater is **Combine Package Manager** (called Combine Hub until 15 Nov 2026). Older text that says "Hub" means it; history lines keep the old name.

## Agreed (user, 13 Nov)

- "I think the blocks and the modules are fine."
- "Kit, Package Manager and Engine are fine too"
- "keep combine pro as the family name for everything. Harvester is the DJ tool. Combine console and combined link are fine to keep as names for the elements that they are."
- Crate: kept, with its wider role (V2-074).

So every name below is agreed. The family is **Combine** (no "Pro" until there are several editions; 18 Nov). Its parts are **Combine Engine**, **Combine Console**, **Combine AudioLink**, **Combine DevKit**, **Combine PackMan**, **Combine Assist** and the API; its products are **Harvesta**, **Crate**, **Bloom** and **Forage**.

## The idea

One family name for the whole thing, and one product name per piece. The farm theme is already there (Harvesta, Combine, Crate, Bloom, Forage), so the family keeps it.

## The layout (user's correction, 13 Nov)

The user: "Wouldn't it be the combine engine down the bottom the modules will be the thing that connects to the combine engine, and the [decks] effects instruments and plugins are the elements that can plug into the modules?" Yes. Three layers, bottom to top:

1. **Combine Engine** at the bottom: clock, mixer and the sound path.
2. **Modules** connect to the engine: Harvesta, Crate, later ones.
3. **Blocks** plug into a module: decks, effects, instruments, plugins.

Two notes that sit behind the picture and don't change it:
- A block is built once and can be used by any module that has a place for it (an effect built for Harvesta also works in a later synth module). Blocks belong to the ecosystem, not to one module.
- A block's sound is processed by the engine, on the module's behalf. To the user and the module builder the block plugs into the module; the module passes it to the engine. Nobody has to think about that except the engine's own developers.

The Combine Kit builds layers 2 and 3. Combine Package Manager installs and updates all three.

## Products (the names people would hear)

| Name | What it is | Called until now |
|---|---|---|
| **Combine** | The whole ecosystem: the engine and everything that runs on it. The family brand for everything. | "Combine Pro", "V2", "the platform", "the project" |
| **Combine Engine** | The core: clock, mixer and slots. Makes and mixes all sound. No screen of its own in v2 beyond the console. | "the core", "the engine", "audio engine" |
| **Harvesta** | One DJ software package, with its own version line: Harvesta 1, 1.1, 1.2 ... then 2, 3 and on. Decks, mixer, FX, controllers. It runs fully alone (the solo gig app) and, from version 2, on the Combine Engine as the DJ module of Combine. | "Harvesta", "DJ module", "Traktor module", "Traktor-style module" |
| **Crate** | The one audio file manager for every module: tracks, recordings and sounds, with a small audio editor. | "Crate", "Harvesta Prep" |
| **Combine Kit** | The SDK: contracts, dev host, test bench, templates. What you open to build a module or a building block by itself. | "the SDK", "expansion engine" |
| **Combine Package Manager** | The small app that installs and updates the engine and the modules. | "the manager", "module manager", "Combine Hub" (until 15 Nov) |
| **Combine Console** | The engine's mixing-desk screen (V2-066). In v3 it is where several players' channels meet. | "the console", "mix station", "master mix", "the core's screen" |
| **Combine Link** | v3: the wired connection between laptops (clock, commands, audio). | "the network link", "the wire", "session link" |
| **Combine API** | The one API across the tool set: commands, state and events, with a description the engine generates of itself; used by the screen, blocks, scripts, other programs and (v3) other laptops. Adopted 13 Nov ("proceed as recommended"). | "the command list", "the network API" |
| **Combine Assist** | The optional MCP server: lets an AI assistant use the Combine API, read-only by default, changes as drafts the user commits, blocked under the gig lock. Adopted 13 Nov; "Farmhand" was the alternative. | |

"Traktor" is only ever Native Instruments' product: the reference Harvesta 1 is matched against. It is never a name for anything of ours.

## Building blocks (the words used when designing)

| Word | Meaning | Not to be confused with |
|---|---|---|
| **Module** | A product on the engine with its own screen: Harvesta, Crate, a future synth workstation. | A plugin; a deck |
| **Deck** | A slot in Harvesta that plays something. Decks 1 to 4 by default, up to 8. | A module |
| **Deck type** | What runs in a deck: Track, Stem, Remix, Live Input, Drum Machine, Synthesizer, Sampler, Sequencer, Plugin. | |
| **Effect** | A block that changes sound, in an FX or insert slot. | |
| **Instrument** | A block that makes sound: drum machine, synthesizer, sampler. Appears as a deck type. | |
| **Block** (short for building block) | Any deck type, effect or instrument: the unit the Kit builds. Technically a CLAP component. | "component", "processor", "extension" (all the same thing until now) |
| **Plugin** | Someone else's block (VST3, CLAP) loaded through the adapter: the user's own licensed copy. | A block of ours |
| **Slot** | A place in the engine that holds a block: deck slot, FX slot, insert slot. | |
| **Script** | A few lines that send commands; the smallest extension. | |
| **Trellis** (also "controller cues") | A song's saved moves: filter, EQ, volume, stem and effect moves stored beside the song in Crate and played back in Harvesta, never written into the file. A song has a clean version and an overlay version. Agreed 13 Nov: "Trellis is a good name for the controller [cues]. But I'm going to still call them controller [cues]". Both words mean the same thing; "Trellis" is the product name, "controller cues" the everyday one. | Ordinary cues and loops; performance capture (a whole set, not one song) |
| **Script** | A few lines of Luau that send commands and read state: in a controller mapping, on an event, as an action cue in a song, or on a user button (V2-087). | A block (scripts make no sound of their own) |
| **Setup** | A chosen set of modules, layout and mappings: "DJ", "Live performer". What a new user picks. | A rig |
| **Rig** | The hardware and its settings: which mixer, controllers, sound card, and in v3 which laptop hosts. | A setup |
| **Session** (v3) | Several players connected to one engine. | |
| **Host / guest** (v3) | The laptop whose engine feeds the PA, and the laptops that join it. | "core laptop", "master laptop" |
| **Master controls** (v3) | The shared window: tempo, levels, status. | |

## Versions

**Decided 15 Nov (user, via V1+ requirements):** Combine Pro is the suite's name, not a version. Each product has its own version line: Harvesta 1.x, 2.x (= Harvesta on Combine Engine), 3.x (= Harvesta with sessions); Crate, Console, Package Manager and the synthesizer each from 1.0. One Harvesta, one repository, one development process; the table below is kept as history.

**One Harvesta (user, 15 Nov, via V3.0 planning, verbatim):** "It needs to be one DJ software package called Harvester, and it will go through its own development lifecycle, version 1, 2, 3 and more." And on what follows parity: "adding new controllers, adding new features, adding new skins, adding new bits and pieces would be version 1.1, 1.2, and possibly even going to version 2 and version 3." So "Harvesta 1" and "Harvesta 2" below are versions of the same product, not two products. Still open, not decided: how Harvesta's own version numbers line up with the suite names Combine Pro 2 and 3; when the Combine Pro copy of Harvesta's code is taken; and what the 1.x line receives after that copy.

| Name | Meaning |
|---|---|
| Harvesta 1 | Today's app. Traktor parity. Stand-alone. |
| Combine 2 | Engine, Harvesta 2, Crate, DevKit, PackMan, Console: one laptop, one user. |
| Combine 3 | Sessions over Combine AudioLink: several users and laptops; and performance capture with its editing. Researched after Combine 2 is published. |

## Notes

1. "Combine AudioLink" and Ableton's "Link" are different things with a similar name. Inside Combine, "Ableton Link" is always written in full when Ableton's sync system is meant. If Combine is ever made public, this name needs a second look.
2. Trademark checks are not part of this project (the user, 18 Nov, via V3.0 planning: "drop the trademark check.  this is not part of this project."). None are run for any name.
3. Older wording still found in the planning files, and what it means now: "the core", "the engine" = Combine Engine; "DJ module" = Harvesta 2; "the SDK" = Combine Kit; "the manager" = Combine Package Manager; "mix station", "the console", "master mix" = Combine Console; "network link", "session link", "audio link" = Combine Link; "component", "processor", "extension" = block; "core laptop" = host.
4. The order of work is [ROADMAP.md](ROADMAP.md); the accepted backbone is in [TECH-STRATEGY.md](TECH-STRATEGY.md).
