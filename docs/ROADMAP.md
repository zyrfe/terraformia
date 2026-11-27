# Terraformia engine roadmap

This roadmap stages the engine that the game in [DESIGN.md](DESIGN.md) runs on. The engine is a full-size planet that can be excavated, flooded, lit by an arbitrary star system, struck by meteors, and viewed from orbit down to a single building without stutter on modest hardware.

Buildings, vehicles, logistics, and the biosphere are built on top of this engine later. They are out of scope here, except that the engine must expose what they will need. Those needs are listed under [Contracts for the layers above](#contracts-for-the-layers-above).

Each stage is divided into work packages sized for one agent session. Read [How to work a package](#how-to-work-a-package) before starting one.

The requirements, invariants, and exit criteria in this document are fixed unless the project owner changes them. The techniques are hypotheses, as in the design document. If a measurement contradicts a proposed technique, change the technique and record what was measured.

## Status

| Stage | Name | Status |
| --- | --- | --- |
| S0 | Workspace and measurement harness | Done 2026-11-26, see [notes](notes/S0.md) |
| S1 | Planet frame and static globe | Not started |
| S2 | Streaming detail and the zoom | Not started |
| S3 | Deformable terrain | Not started |
| S4 | Star system, light, and sky | Not started |
| S5 | Insolation and temperature | Not started |
| S6 | Liquids I: basins and levels | Not started |
| S7 | Liquids II: flow and phase | Not started |
| S8 | Impacts | Not started |
| S9 | Hosting buildings and vehicles | Not started |
| S10 | Integration and hand-off | Not started |

## Requirements

Packages cite these by number.

| ID | Requirement |
| --- | --- |
| R1 | Terrain deforms under excavators and other earth-moving equipment, and every cubic metre moved is accounted for by material. |
| R2 | The camera moves from a single building to a whole hemisphere and back without stutter or visible popping. |
| R3 | Surface liquids are defined by data. Water, methane, sulfuric acid, and others use the same model with different properties. |
| R4 | Day and night follow from the system's bodies: several stars of different size and brightness, moons that eclipse them, or a gas giant parent that dominates the sky. |
| R5 | Highly eccentric orbits produce large swings in light and temperature. |
| R6 | Any axial orientation works, including an axis lying in the orbital plane and retrograde rotation. |
| R7 | Meteor impacts occur intermittently, deform the terrain, and affect liquids, sky, and anything built nearby. |
| R8 | The engine is a foundation for buildings, trucks, trains, boats, and dirigibles. Ground, liquid surface, and air are each something an entity can be placed on and query. |
| R9 | All of the above holds on the baseline hardware, on planets from Moon-sized (radius 1,737 km) to 2.5 times Earth's radius (15,928 km). |

## Targets and budgets

**Baseline hardware.** An Apple M1 with 16 GB, and a Ryzen 7 3800X with an RTX 3060 12 GB. The M1's integrated GPU is far weaker than the 3060, so the M1 is the binding case for rendering. The PC is the check that nothing depends on Apple hardware or Metal.

**Development machine.** Current development is on an M1 Max with 32 GB, which is well above baseline. Until a base M1 is available, the harness provides a baseline-proxy mode: worker threads capped at 4, render target at four times the pixel count of 1080p, and the memory budget asserted. Proxy results are provisional and must be labelled as such.

**Budgets.** These are proposals for the engine alone, with no gameplay content. They are set tighter than the 30 fps floor in the design document so that buildings, vehicles, and vegetation have headroom.

| Measure | Budget |
| --- | --- |
| Resolution | 1920 × 1080 |
| Mean frame time | 16.7 ms or less |
| Worst frame in a scripted flight, after warm-up | 33.3 ms or less |
| Main-thread time spent on streaming and uploads | 2 ms per frame or less |
| Process memory, including GPU allocations | 4 GB or less |
| Zoom from hemisphere view to 50 m altitude | 6 s, with full detail present within 1 s of the camera stopping |
| Terrain edit to visible change | 100 ms or less |
| Load of a saved world to first interactive frame | 5 s or less |

A stutter is any frame over the worst-frame budget. A scripted flight with one stutter fails.

## Invariants

Every stage keeps these true.

1. **One terrain.** The mesh, queries, collision, liquids, climate, and impacts all read the same terrain through one sampling interface. Nothing keeps a private copy of the ground that can disagree with it.
2. **Simulation is separate from rendering.** Simulation crates are plain Rust libraries with no rendering dependency. They run headless, are deterministic for a given seed and input sequence, and are covered by tests that need no window.
3. **Positions are 64-bit in the planet's frame.** Rendering uses 32-bit positions relative to the camera. No 32-bit absolute planet position exists anywhere.
4. **Frame cost does not scale with planet size.** Work proportional to the planet happens once at world creation or in background tasks. Per-frame work is bounded by explicit budgets.
5. **Nothing assumes Earth.** Radius, gravity, liquids, atmosphere, and the star system are parameters of the world. A constant that is true only of Earth is a bug.
6. **Mass is conserved.** Terrain material and each liquid substance have a ledger. Every operation reports what it removed and where that went, including stated losses.
7. **Saves are versioned and complete.** A save and reload reproduces terrain, liquids, sky state, and pending events exactly.
8. **Every stage ends with a measurement.** A stage is not done until its bench scenarios run and their results are recorded.

## Frames, time, and addresses

**Frames.**
- *System frame*: inertial, centred on the system barycentre, 64-bit metres. Orbits are computed here.
- *Body frame*: fixed to the rotating planet, origin at its centre, 64-bit metres. Terrain, liquids, buildings, and vehicles live here.
- *Render frame*: centred on the camera, 32-bit. Only the renderer uses it.

**Time.** Simulation time is a 64-bit count of seconds advanced in fixed steps. Orbits and rotation are closed-form functions of time, so they tolerate any time warp or skip. Stepped systems such as climate and liquid transfer declare a maximum step. Under high warp they sub-step or switch to an averaged form.

Day length, year length, and time warp are parameters, and their gameplay values will be settled later. The engine must be correct across these bounds:

| Parameter | Bounds |
| --- | --- |
| Rotation period | 2 hours to tidally locked, prograde or retrograde |
| Orbital period | 1 day to 1,000 years |
| Orbital eccentricity | 0 to 0.9 |
| Obliquity | 0° to 180° |
| Stars in the system | 1 to 4 |
| Moons, or sibling moons of a giant | 0 to 8 |
| Time warp | Paused to 1,000,000× |

Tests and presets should sit at the ends of these ranges as well as in the middle. If a bound proves too costly to support, record the measurement and propose a narrower one.

**Terrain addresses.** The planet is an icosahedron whose 20 triangular faces subdivide recursively, each triangle into four.
- A *level* is a subdivision depth. Level 0 is a whole face.
- A *sample* is one elevation value at a lattice vertex of some level. On the largest planet, level 24 has samples about 1 m apart.
- A *patch* is a triangle at some level, drawn as a small fixed-size mesh. Patches are what the renderer streams.
- A patch or sample address is a face number plus a path, and fits in 64 bits.
- Samples on a shared edge or corner have one canonical address, whichever face they are reached from.

## Contracts for the layers above

The gameplay layers will be built against these interfaces. Each is delivered by the stage shown and exercised with stand-ins in S9.

| A layer needs to | The engine provides | Stage |
| --- | --- | --- |
| Place a building or vehicle on the planet | An anchor: 64-bit body-frame position and orientation, converted to a render transform by the engine | S1 |
| Follow the ground | Height, normal, slope, and material at a point, ray casts, and nearby collision geometry | S3 |
| React when the ground changes | Terrain-changed events with the affected region | S3 |
| Level a site or cut a grade | The same edit interface the excavator uses | S3 |
| Snap to a grid | A planet-wide triangular lattice at a named build level, with hexagonal footprints made of six triangles | S9 |
| Know the light | Per-star direction and illuminance at a point, eclipse state, and local solar time | S4 |
| Know the weather | Temperature at a point, air density and pressure at an altitude | S5 |
| Float | Liquid surface elevation, depth, substance, flow velocity, and ice state at a point | S6, S7 |
| Fly | Air density at altitude for buoyancy. Wind is a stub that returns zero until a later roadmap | S5 |
| Find things nearby | A spatial index keyed on terrain addresses | S9 |
| Stay cheap when far away | Interest tiers that tell a layer whether a region is near the camera, visible from afar, or unobserved | S9 |
| Survive a catastrophe | Impact forecast and impact events with crater geometry and damage radii | S8 |

## Workspace

One Cargo workspace. Simulation crates are plain Rust and use 64-bit `glam` types. Only `terra_engine` and the application depend on Bevy.

| Crate | Owns |
| --- | --- |
| `terra_core` | Frames, time, 64-bit math helpers, icosahedral addressing, lattice geometry |
| `terra_terrain` | Base terrain function, column model, edit store, sampling and query interface, persistence |
| `terra_celestial` | System definition, orbits, rotation, ephemeris, sky and eclipse queries |
| `terra_climate` | Insolation, temperature, atmosphere profile |
| `terra_liquid` | Substances, basin analysis, levels, transfer, phase |
| `terra_impact` | Impact schedule, crater shapes, secondary effects |
| `terra_engine` | Bevy plugins: streaming, meshing, materials, sky, liquid surfaces, camera, anchors, ECS wiring |
| `terra_bench` | Scenario scripts, capture, reports |
| `terraformia` | The application binary |

World and system presets are data files under `assets/worlds/` and `assets/systems/`.

## Stages

Dependencies:

```
S0 ─ S1 ─ S2 ─ S3 ─ S6 ─ S7 ─ S8 ─ S10
      │         │         ↑
      │         └─ S9 ────┼────────↑
      └─ S4 ─ S5 ─────────┘
```

S4.1 and S4.2 are headless and can start as soon as S1.1 lands, in parallel with S2 and S3. S4.3 onward needs S2. S9 needs S3 and gains liquid stand-ins once S6 lands.

### S0. Workspace and measurement harness

Goal: an empty window, and the tools to tell whether anything built later meets its budget.

- **S0.1 Workspace.** Create the workspace and crates above. Initialise the project with the latest stable Bevy on crates.io, which was 0.20.1 on 2026-11-26. Stay on the latest stable release as the project proceeds, upgrading between stages and never in the middle of one. Add one command that runs formatting, `clippy -D warnings`, and all tests.
- **S0.2 Bench harness.** `terra_bench` runs a named scenario: a scripted camera path and input sequence against a named world and system preset. It records every frame time, peak memory, and screenshots at marked waypoints. It writes a JSON report and exits non-zero if a budget is exceeded. It supports baseline-proxy mode and records the machine it ran on.
- **S0.3 Debug overlay.** An in-app overlay with a frame-time graph and named counters that later stages register, such as patches drawn and tasks pending.

Exit:
- A trivial scenario runs from the command line and produces a report and a screenshot.
- The report fails when a budget is deliberately set too low.

### S1. Planet frame and static globe

Goal: a correctly sized planet with no precision artefacts, drawn at one fixed detail level. Serves R9 and invariant 3.

- **S1.1 Core math and addressing.** In `terra_core`: frames, direction-to-address and address-to-direction, parent, children, and neighbours including across face edges and around the 12 icosahedron corners, canonical addresses for shared samples, and the area each sample represents. Property-test all of it.
- **S1.2 Base terrain function.** A seeded, deterministic elevation for any direction on the sphere, stable in 64-bit at 1 m spacing. It must be band-limited by level, so that a coarse level is a faithful average of the fine levels beneath it. Include world presets `moon_min`, `earthlike`, and `max`. Measure samples per second per core.
- **S1.3 Floating origin and static globe.** Evaluate `big_space` against the pinned Bevy version. On 2026-11-26 its only release for Bevy 0.20 was a release candidate, 0.14.0-rc.0. If it is unsuitable, or too unstable to depend on, write the minimal camera-relative transform system instead. Draw the globe at a fixed level with a simple orbit camera.

Exit:
- On `max`, converting a body-frame position within 10 km of the camera to the render frame has error under 0.1 mm, tested at the equator, a pole, a face edge, and an icosahedron corner.
- A 1 m marker on the surface, viewed from 2 m, shows no visible jitter as the camera moves. Check screenshots at each test location.
- Neighbour and canonical-address property tests pass for every face pair and corner.

Hypotheses under test: icosahedral subdivision as the terrain structure; `big_space` as the floating origin.

### S2. Streaming detail and the zoom

Goal: R2. The camera moves between orbit and ground with detail arriving ahead of need.

- **S2.1 Patch selection.** A pure function from camera state and a detail budget to the set of patches to draw, chosen by projected error with hysteresis. Headless property tests assert that the set covers the sphere exactly once for any camera.
- **S2.2 Generation pipeline.** Patches build on background tasks with priority by projected error and predicted camera motion, cancellation of stale requests, and a least-recently-used cache so that zooming back out reuses what was built. Uploads to the GPU obey the main-thread budget. The coarsest levels stay resident, so there is always something to draw.
- **S2.3 Patch rendering.** Fixed-topology patch meshes with shared index buffers and pooled vertex buffers. A parent stays visible until all its children are ready. Vertices morph between levels so transitions are continuous. Edges between patches of different levels have no cracks. Shade by slope, altitude, and material so screenshots are legible.
- **S2.4 Camera.** In orbit, dragging rotates the globe. Near the ground, dragging follows the surface and the camera can tilt to the horizon. Zoom keeps the surface point under the cursor fixed. Speed scales with altitude. The near plane scales with altitude. Passing over a pole is uneventful.
- **S2.5 Scenarios and tuning.** Bench scenarios `zoom_sweep` (hemisphere to 50 m and back, three times, at different sites), `pole_pan`, and `face_crossing` (low flight across a face edge and an icosahedron corner). Tune until they pass.

Exit:
- `zoom_sweep`, `pole_pan`, and `face_crossing` pass every budget on `moon_min` and `max`.
- Leak test: the scenarios render against a saturated clear colour, and no screenshot shows that colour inside the planet's silhouette.
- The second and third sweeps in `zoom_sweep` are no slower than the first.

Hypotheses under test: CPU generation is fast enough on four cores; vertex morphing removes visible popping; a parent-until-children rule is enough to prevent holes.

### S3. Deformable terrain

Goal: R1. The ground can be cut and filled at any scale, and the change is visible, queryable, accounted for, and saved.

- **S3.1 Column model and edit store.** Each sample has a base elevation and strata from the base function, plus a stored change: a cut depth, and a fill thickness with its material. Edits are stored sparsely in tiles at the level the edit was made, from 1 m excavator work to kilometre-scale craters. An edit across a face edge writes every tile that shares the affected samples. Applying an edit returns a receipt of volume removed and deposited by material, using true sample areas.
- **S3.2 Edit shapes.** Cut to a plane, cut to a grade along a path, cut to an arbitrary profile, fill to a surface, deposit a volume as a heap at a material's angle of repose, and level a pad. The crater stamp in S8 uses the same interface.
- **S3.3 Runtime integration.** An edit marks affected patches at every level. Near patches rebuild within the edit-latency budget. Coarser levels receive a filtered version, so a large cut remains visible from orbit. Editing obeys the same main-thread budget as streaming.
- **S3.4 Queries and events.** Height, normal, slope, material, and ray cast against the current terrain, valid immediately after an edit. Terrain-changed events carry the affected region.
- **S3.5 Persistence.** Versioned save and load of the edit store. Reloading reproduces every sample exactly.
- **S3.6 Exposed material.** Cut faces show the strata they pass through, and fill is visibly distinct from undisturbed ground.

Exit:
- Conservation test: a sequence of random cuts and fills leaves the ledger balanced to within floating-point tolerance, and the receipts sum to the volume difference measured by sampling.
- A cut across a face edge and across an icosahedron corner has one continuous floor before and after save and reload.
- Bench scenario `dig_continuous` (a 1 km by 100 m by 20 m cut made progressively while the camera circles, then a zoom to orbit) passes every budget on `max`, and the cut is visible in the orbital screenshot.
- The save file for that scenario is under 50 MB.

Hypotheses under test: a single elevation per direction plus a fill layer is enough for the first playable; sparse multi-level tiles keep saves small.

### S4. Star system, light, and sky

Goal: R4 and R6, and the geometric half of R5. Light at any place and time follows from where the bodies are.

- **S4.1 System model.** In `terra_celestial`: a hierarchy of bodies on Keplerian orbits about their parent or a shared barycentre, covering multiple stars, a planet with moons, and a world that is itself a moon of a giant. Each body has a radius, a rotation period, and an axis in any orientation. The state of every body is a closed-form function of time. Presets: `earthlike`, `binary`, `gas_giant_moon`, `tilted` (98° obliquity), `eccentric` (eccentricity 0.7), and `stress` (four stars, eight moons, eccentricity 0.9, at the upper bounds above).
- **S4.2 Sky queries.** For a body-frame point and time: each star's direction, angular size, and irradiance by inverse-square distance; the fraction of each star's disc hidden by any moon or parent; light reflected from moons and a parent giant; and local solar time for each star.
- **S4.3 Lighting.** One directional light per star, with colour from its temperature and illuminance from the sky query. Decide and measure a shadow policy, starting with cascaded shadows for the brightest star only. Eclipse shadows are evaluated per pixel in orbital views, so the shadow of a moon is a spot crossing the globe, and as a scalar near the ground.
- **S4.4 Sky and atmosphere.** Star discs at correct angular size, moons and a parent giant with correct phase, a star field, and an atmosphere defined per world. Evaluate Bevy's built-in atmosphere first, from the ground and from orbit, with several suns. Measure its cost on baseline. Replace it only if it fails.
- **S4.5 Time controls.** Pause, warp, and jump to a time. Bench scenario `sky_presets` captures each preset at dawn, noon, eclipse, and night, from the ground and from orbit.

Exit:
- `earthlike` reproduces day length by latitude and season to within one percent, and a solar eclipse with an umbra under 300 km wide.
- `eccentric` shows the expected irradiance ratio between closest and farthest approach, ((1 + e) / (1 − e))².
- `tilted` gives each pole continuous daylight for close to half the orbit.
- `gas_giant_moon` shows a daily eclipse by the parent and measurable reflected light at night on the facing hemisphere.
- `sky_presets` passes every budget, including `stress`.

Hypotheses under test: Bevy's atmosphere is affordable on baseline with more than one sun; one shadowed star is enough.

### S5. Insolation and temperature

Goal: R5. Temperature follows from light received, so eccentric orbits and extreme tilts have consequences.

- **S5.1 Insolation field.** A coarse global grid on the icosahedral lattice, around level 6. Each cell accumulates flux from every star, including eclipses and reflected light, as instantaneous and running-mean values.
- **S5.2 Temperature.** An energy balance per cell with albedo and thermal inertia by surface type, a greenhouse parameter per world, and lateral heat diffusion. Temperature at a point adds a lapse rate with elevation. Air density and pressure at altitude come from a per-world atmosphere profile.
- **S5.3 Warp stability and overlays.** Stepping remains stable and gives consistent seasonal results across the time-warp bounds, on worlds at both ends of the rotation and orbital period bounds. Temperature and insolation can be draped on the globe as overlays.

Exit:
- `earthlike` annual-mean insolation at the top of the atmosphere is about 417 W/m² at the equator and 173 W/m² at the poles, within five percent.
- `tilted` gives the poles more annual insolation than the equator.
- `eccentric` produces a seasonal temperature swing set by distance, the same in both hemispheres.
- A year simulated at 1× sub-stepping and at maximum warp agree on seasonal mean temperature per cell within 1 K.
- Climate stepping costs under 0.5 ms per frame on baseline.

### S6. Liquids I: basins and levels

Goal: R3 at rest. Given terrain and a volume of any liquid, the engine knows where it sits.

- **S6.1 Substances.** A data-defined substance has density, viscosity, melting and boiling points, latent heats, optical properties, and free-form tags such as corrosive or flammable for the gameplay layers. Ship water, methane, and sulfuric acid.
- **S6.2 Basin analysis.** For a region of terrain, find the depressions, their spill points, and how they nest and merge as they fill. Given a volume per basin, compute surface levels, overflowing into neighbours in the correct order. The Fill–Spill–Merge method of Barnes, Callaghan, and Wickert (Earth Surface Dynamics, 2021) is the proposed approach. Update incrementally from terrain-changed events rather than recomputing the region.
- **S6.3 Liquid surfaces.** Render each liquid body with the same patch streaming as terrain, from orbit to shoreline, using its substance's optical properties. Colour varies with depth. A world can hold more than one substance, each in its own bodies.
- **S6.4 Queries and persistence.** Surface elevation, depth, and substance at a point. Liquid-changed events. Volumes and levels are saved and reloaded exactly.

Exit:
- On a synthetic two-basin terrain, filled volume against level matches the analytic answer, and overflow begins at the spill elevation.
- Lowering the divide with an S3 cut moves the spill point, and the levels update within one second.
- Bench scenario `flood` (fill the upper basin, zoom shoreline to orbit) passes every budget with water and with methane, and the two are visibly different.
- Volume per substance is conserved across the scenario.

### S7. Liquids II: flow and phase

Goal: R3 in motion, and the liquid half of R5. Liquids move between basins over time and change phase with temperature.

- **S7.1 Transfer over time.** Discharge through an outlet follows from the head above it, the outlet's cross-section read from terrain, gravity, and viscosity. Sources and sinks have rates. Two connected basins equalise over time instead of instantly.
- **S7.2 Phase.** Climate drives evaporation, freezing, and thaw. Ice is a surface state with thickness. Vapour goes to a per-substance global reservoir and returns by a simple rule. The ledger covers all three phases.
- **S7.3 Flow visuals.** Current, foam, and falls are rendered from the transfer state, so falls weaken as levels equalise. A local, detailed flow simulation in a window around an active breach is a hypothesis to test here, not a commitment.
- **S7.4 Queries.** Flow velocity and ice state at a point, for boats and for anything built on a shore.

Exit:
- Bench scenario `breach`: cutting through the divide below the upper lake's level starts a flow, the upper level falls as the lower rises, and the flow stops when they equalise. With a steady source, the falls persist.
- On `eccentric` with water, a lake freezes over near the far point of the orbit and thaws on approach.
- Total mass per substance across liquid, ice, and vapour is conserved through a full orbit.
- `breach` passes every budget.

### S8. Impacts

Goal: R7. Meteors arrive on a schedule the player could have foreseen, and change the world through the same systems the player uses.

- **S8.1 Schedule.** A seeded process generates impacts with a size distribution and rate set per world. Each impact has a time, place, arrival direction, and energy that are fixed in advance, so it can be forecast and survives save and reload.
- **S8.2 Crater.** An edit shape with a bowl, a raised rim, an ejecta blanket, and a central peak above a size threshold. It applies through the S3 interface at the level that suits its size. The receipt balances excavated material against rim, ejecta, and a stated vaporised fraction.
- **S8.3 Secondary effects.** Basins are re-evaluated, so a crater can hold liquid or drain a lake. Displaced liquid is accounted for. Damage-radius events are emitted for the gameplay layers. Dust raises the sky's optical depth and dims insolation for a time.
- **S8.4 Visuals.** Entry streak, flash, plume, and settling dust, visible from the ground and from orbit.

Exit:
- The same seed produces the same impacts at the same times across runs and across save and reload.
- A crater spanning a face edge is continuous, and the ledger balances.
- An impact on a lake shore changes that basin's level and spill point correctly.
- Bench scenario `impact` (a 2 km crater formed in view, then a zoom to orbit) passes every budget.

### S9. Hosting buildings and vehicles

Goal: R8. Prove with stand-ins that the gameplay layers can be built on the contracts, before anyone builds them.

- **S9.1 Anchors and index.** Anchored entities, a spatial index on terrain addresses, and interest tiers per region.
- **S9.2 Build lattice.** Address the triangular lattice at a named build level, starting with the level whose triangle edge is nearest 8 m. Report the actual edge length on `moon_min`, `earthlike`, and `max`, and how much it varies across a face, so the cell size can be judged in practice. Drape its grid lines on the terrain within a radius of the cursor. Level a hexagonal pad through the S3 interface and place a stand-in on it.
- **S9.3 Movers.** Stand-in boxes that follow the ground, follow a liquid surface, and hold an altitude in the air, each using only the public queries. Instances draw in tiers by projected size: full mesh, simplified mesh, a point of light, nothing.
- **S9.4 Scenario.** Bench scenario `entities`: 10,000 static stand-ins and 1,000 movers spread over a region, through a zoom sweep and a terrain edit beneath some of them.

Exit:
- `entities` passes every budget on `max`.
- Stand-ins on edited ground receive a terrain-changed event and re-seat themselves.
- No stand-in uses anything outside the contract table. Any gap found is fixed in the engine and added to the table.

### S10. Integration and hand-off

Goal: everything at once on baseline hardware, and a recorded result.

- **S10.1 Full scenario.** Bench scenario `full` on `max` with `gas_giant_moon`: a zoom sweep during continuous excavation, a breach, an eclipse, and an impact, with the S9 stand-ins present.
- **S10.2 Soak.** One hour of scripted play with no growth in memory and no stutter.
- **S10.3 Platforms.** Run every scenario on a base M1 and on the baseline PC. Record the results.
- **S10.4 Record.** Update the design document's performance section with measured figures, the confirmed baseline, and any technique that changed.

Exit:
- `full` and the soak pass on both baseline machines.
- A save taken mid-scenario reloads to an identical state.

## How to work a package

1. Read [AGENTS.md](../AGENTS.md), [DESIGN.md](DESIGN.md), and this document's Requirements, Invariants, Frames, Contracts, and your stage.
2. Stay inside the crates your package names. If you must change another crate's public interface, make the smallest change that works and list it in your report.
3. Put logic in the simulation crates and test it headless. Keep `terra_engine` thin.
4. Before reporting, run the check command from S0.1 (`cargo ci`) and the bench scenarios your stage names (`cargo scenario <name>`, and `--proxy` for baseline-proxy mode). Open the screenshots and look at them.
5. If a proposed technique misses its budget, try an alternative. Write what you measured and what you chose in `docs/notes/<stage>.md`.
6. Update the status table and the contract table if either changed.
7. Report what you built, where the evidence is, what deviates from this document, and what remains open. Do not report an exit criterion as met unless you ran it. If you could not run a windowed scenario, say so.

## Open decisions

These belong to the project owner. Each has a proposal that packages should assume until it is settled.

| Decision | Proposal |
| --- | --- |
| Engine-only frame budget | 60 fps at 1080p on baseline, as in the budget table |
| Engine-only memory budget | 4 GB, leaving the rest of a 16 GB M1 for the system and the gameplay layers |
| Finest terrain sample spacing | About 1 m |
| Build lattice cell size | Start with a triangle edge near 8 m and judge it in S9.2. Because levels halve from the face edge, the exact size varies with planet radius by up to a factor of two unless the face is first divided by a per-world integer |
| Several liquids on one world | Allowed, one substance per body of liquid, no mixing |
| Access to a base M1 and the baseline PC | Needed by S10.3. Proxy mode until then |

## Deferred

These are in the design document or concept art and are not covered by this roadmap.

- **Tunnels, arches, and overhangs.** One elevation per direction cannot represent them. S3 should leave room for patches with masked triangles so that a portal can be cut later, and nothing more.
- **Wind and weather.** The air query returns density and temperature. Wind, clouds, and precipitation patterns are a later roadmap.
- **Erosion and sediment.** Liquids do not reshape terrain in this roadmap.
- **Vegetation and populations.** The biosphere reads temperature, moisture, and substrate from the engine, and has its own roadmap.
- **Rigid-body physics.** Vehicles are expected to follow paths using the ground and liquid queries. Whether a physics engine is needed is a gameplay-layer decision.
- **Collapse of undermined rock.** Depends on overhang support.
