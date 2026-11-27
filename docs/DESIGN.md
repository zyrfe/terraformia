# Terraformia

Terraformia is a planet-scale terraforming game built in Bevy, with macOS as the first target and cross-platform support as the intent. The player reshapes the land, builds the industry to move what they excavate, and chooses which organisms to introduce. A successful project changes what the player can do next. The ridge removed to connect two lakes might also supply the stone for a port, and the breakwater built from that stone might create a habitat the player never intended.

The planet scale, deformable terrain, heavy industry, and player-directed biosphere are the design pillars. The systems and performance targets below are proposals for testing them.

## The player’s work

1. **Survey a region.** Read the grades, exposed rock, drainage divides, and existing habitat. Choose a physical outcome, such as opening an inland basin to shipping.
2. **Plan the works.** Lay out a cut, a destination for the spoil, and a route between them. Show estimated excavation volume, haulage, and the water level at which a breach is likely. The player should be able to compare a short, deep cut with a longer, shallower one.
3. **Build capacity.** Put an excavator, loading yard, railway, and receiving site to work. Watch where material accumulates. Upgrade the part limiting the project.
4. **Live with the result.** Water finds the new outlet. Shores move, freight routes open, and new habitats become available. The next project begins with the landscape and populations the last one left behind.

Progression expands the scale of an intervention. Early machinery might grade a rail approach. Later equipment can open a drainage divide. A mature industry can connect watersheds, and established species can spread through those connections on their own.

## Port Meridian

The visual reference follows one valley from **Survey** to **Port Meridian**. A survey camera on the bluff gives the player a repeatable view. The twin spires and the curve of the railway make the place recognizable through every change.

| Stage | What the player sees | What must be true in the game |
| --- | --- | --- |
| 01 · Survey | A dry basin, exposed strata, a crane, and the first rail approach | The ridge has a measurable height. The player can inspect two possible cuts and choose where to send the spoil. |
| 02 · First Water | A lake occupies the upper basin. The lower works are still dry. | A water source fills the basin. Its volume and terrain determine the shoreline and how much more cutting will open an outlet. |
| 03 · Breakthrough | Water pours through the excavation beside the working railway. | The cut has crossed the waterline. The upper basin loses water as the lower one gains it. The falls weaken as the levels equalize unless an inflow sustains them. |
| 04 · Port Meridian | A navigable channel, quays, wooded slopes, and an industrial waterfront share the valley. | The channel has sufficient depth, the hauled rock has a destination in the harbor works, and vegetation has established where conditions permit. |

These are milestones a player could produce. If the upper lake has a steady inflow and the lower basin drains to the sea, a higher cut could sustain a cascade and leave room for two separate ports. Both outcomes should make sense from the same overlook.

## Planet, terrain, and camera

**World size and starting conditions.** The intended range begins at roughly the size of the Moon. For the upper bound, the working assumption is 2.5 times Earth’s radius, or 6.25 times its surface area. Start conditions should change the first engineering decision. A barren basin makes securing liquid a priority. Craggy terrain makes rail grades and spoil placement significant from the outset. A methane swamp starts with occupied lowlands and a distinct liquid and climate regime. Its path to a water-based ecosystem is an open design question.

**Editable ground.** Use an icosahedron as the candidate for dividing the globe into patches. Subdivide its triangular faces wherever more resolution is needed, with one elevation per surface direction. This can represent deep cuts, embankments, terraced mines, and drainage channels. Store a reproducible base terrain plus persistent changes to elevation and material in worked areas. The visible mesh, excavation tools, collision, rail grades, and water model should all read from that terrain. A cut made across a face boundary must have one continuous floor, including after a save and reload. Planetary terrain rendering has precedent for this kind of adaptive subdivision. [Planetary-Scale Terrain Composition](https://www.evl.uic.edu/news/2009/2009-04-16-1561/)

**Rock features.** Give ledges, arches, and overhangs their own local meshes and collision. An excavator undermining an arch is a deliberate test case. Removing its support needs a visible outcome, such as detachment or collapse, and any recoverable rock needs to enter the same material accounting as an ordinary cut.

**Navigation.** Keep persistent positions in high-precision planet coordinates and render nearby geometry relative to the camera. In orbit, dragging rotates the globe. At construction height, dragging follows the local ground and the camera can tilt toward the horizon. Zoom keeps the selected surface point under the cursor, so a player can descend on a particular switch or pump. Stream visible patches by their projected detail and join edges across neighboring resolution levels. Test panning over a pole, crossing a patch boundary, and returning from orbit to a moving train. Bevy’s large-world example is a reference for evaluating precision. [big_space](https://github.com/aevyrie/big_space)

## Stars, orbit, and impacts

A world’s sky is part of its starting conditions. The system may hold more than one star, each with its own size, colour, and brightness. Moons can eclipse them. The world may itself be a moon of a gas giant, whose shadow and reflected light shape its calendar. The orbit may be eccentric enough that the seasons come from distance, and the axis may lie nearly in the orbital plane, giving each pole a long season of light and then of dark.

Light and temperature at any place should follow from where these bodies are, so the player can foresee a long eclipse or a close approach and plan for it. A sea that freezes at the far end of the orbit closes a shipping route until it thaws.

Meteors strike intermittently. An impact deforms the ground through the same terrain as an excavator, and its ejecta enters the same material accounting. A crater can open a new basin, breach a divide, or destroy work in progress.

## Industry and logistics

The player calls the first buildings down from orbit. A power station unfolds on its landing feet, and a machine shop opens its cargo shell into a work deck. Once the player can quarry, process, and shape local materials, the buildings themselves become products of the settlement. A pump house can stand on stone from the channel it drains. The proposed building designs trace that transition from orbital freight to local construction. [Building concept art](concepts/buildings/README.md)

Captain of Industry is the reference for physical material flow. Here, progression concentrates work into a few exceptionally capable machines. The intended scale reaches equipment roughly ten times the size of today’s largest earthmovers and networks on the order of a hundred gargantuan trains. The operator’s stairs, service vehicles, trackside equipment, and time it takes a consist to clear a switch should make that scale legible.

For a sense of throughput, a rectangular cut 1 km long, 100 m wide, and 20 m deep yields 2 million m³ of material. At an illustrative density of 2.5 t/m³, a train carrying 50,000 tonnes would make 100 loaded trips. These figures give the design a scale to test. In play, the actual excavation profile and material determine the load.

An excavator upgrade might fill the loading yard faster than trains can empty it. Faster loading might expose a passing-loop bottleneck. The player needs to see tonnes per hour, stockpile capacity, and where trains spend time waiting. Distant trains can advance by track occupancy and scheduled movements. Their cargo, positions, and reservations must still agree when the player visits. Reusing the spoil for a breakwater gives both ends of the line a purpose.

Trains are the first mode of transport. Trucks, boats, and dirigibles are intended to follow, so the ground, the liquid surface, and the air each need to be something a vehicle can be placed on and travel through.

## Water and the biosphere

The liquid is a property of the world. Water, methane, and sulfuric acid differ in density, freezing and boiling points, and appearance, and the same model must carry any of them.

Track liquid volume by basin, with sources, losses, and spill elevations at the boundaries. Re-evaluate affected outlets as excavation proceeds. Render the visible current, foam, and spray from the resulting flow. A player who stops the pumps should be able to watch the falls subside and inspect where the water went.

Let the player establish pioneer plants where moisture, temperature, and substrate support them, then introduce grazers, predators, or competitors as habitat develops. Track populations and dispersal by region so an unattended coast can change while the player works elsewhere. Nearby vegetation and animals should reflect those populations. Regional trends, habitat maps, and visible changes on the ground give the player a way to understand a surprise and act on it.

For example, the player plants reeds along a newly flooded rail embankment. A sheltered harbor favors an introduced grazing crab. As the population spreads and reed cover falls, the embankment begins to erode. The player could reinforce the railbed, restore habitat for a predator, or accept a crab-dominated shore. Connecting the next watershed now has an ecological cost alongside its freight benefit.

## Visual target and first playable test

Aim for the reference’s fidelity at the elevated survey-camera distance. Give the cliffs distinct strata, fractured silhouettes, and talus at their feet. Keep the rail alignment and machinery readable against the ground. As the watershed changes, exposed wet rock, a receding waterline, and vegetation spreading up tributaries should reveal its history. Bevy’s raster rendering and atmospheric scattering are the proposed baseline for the dusty far rim and the later, greener coast. The mature waterfront is the visual stress case, with reflective water, tree canopies, moving freight, buildings, and long shadows in one view. [Bevy atmosphere and lighting](https://bevy.org/news/bevy-0-18/#atmosphere-occlusion-and-pbr-shading)

Build one watershed on a full-radius planet, one editable divide, two basins, one excavator, one freight route, and a survey camera. The first playable milestone ends at **Breakthrough**. Use the following observations to judge it.

- Make two different cuts from the same starting save. Water must first cross at each chosen outlet. Convert the excavated volume to tonnes using the density of each material, then account for that mass in deliveries, train cargo, and remaining stockpiles.
- On the largest proposed planet, cut across a terrain-patch boundary. Zoom from rail height to orbit, pan away, save, reload, and return. Check the cut, shoreline, track alignment, train cargo, and camera stability.
- Capture Survey, First Water, and Breakthrough from the same overlook. The route of the excavation, the destination of the spoil, and the cause of the flood should be apparent in the images.
- The baseline machines are an Apple M1 with 16 GB and a Ryzen 7 3800X with an RTX 3060 12 GB. Use 1080p at 30 fps as the floor for the complete game. The [engine roadmap](ROADMAP.md) sets a tighter budget for the engine alone. Record frame times and peak memory during excavation, the breach, and the descent from orbit. Performance remains unmeasured.

After the breach works, use the same save to test a pioneer species, a population overshoot, and its visible effect on the shoreline. Build out the mature harbor to test the fourth view. Those tests should inform the minimum Mac specification, the smallest supported excavation, and how much ecological time passes during a freight project.
