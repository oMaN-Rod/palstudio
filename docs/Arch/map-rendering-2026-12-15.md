# Sunreach markers and scenery detail

Sunreach is the sky-island region of `MainMap`. The English travel table identifies `WatchTower_22` as Sunreach Watchtower at (-809414.25, 23955.22, 47985.81) cm. The eight `skyisland_` alpha spawns, six `SkyIsland_` travel statues and the Sorajima tower share the same MainMap transform. The separate `Tree` area contains the World Tree and opens at its tile midpoint.

## Marker alignment

The World Tree terrain height at WatchTower_WorldTree_1 is 18,242 cm. The extracted actor stands at 36,813.11 cm. Sampling the height field at the right XY still puts the ground marker 185.71 m below the actor. Several other landmarks sit on platforms, and modifying the terrain would also raise anything below them.

In both 3D areas, `scene/elevatedMarkers.ts` projects the same absolute game height as the model and beam through MapLibre's custom layer matrix. A transparent canvas draws registered map sprites above the blur band. Visible marker rectangles drive pointer picking in reverse paint order. The popup and hover card use the same projection. Features without a finite altitude fall back to terrain projection. The original MapLibre symbol layers handle both 2D views and ordinary ground points in 3D. The overlay uses the map area to select the correct world scale. It projects portal outlines and base radii at altitude and excludes those features from the draped sources. The split is per actor, so a mixed mainland and Sunreach view works at any camera centre. The ◎ control hides or restores the marker overlay without changing individual layer selections.

The parser keeps the three floating Sorajima landscapes out of the ground DEM. The underlying ocean follows the MainMap sea level even where the 2D raster depicts land. At 3D detail zooms, a feathered water plane samples open ocean south of the islands to cover the duplicate atlas artwork. It shares the scenery texture, depth test and fog uniforms and leaves the 2D tiles unchanged. The scene still uses the exported scenery meshes for island geometry.

## MainMap water

Both Plane2 actors of class BP_SimpleWater in PL_MainWorld5 have a Z coordinate of −2,102.615 cm. The DEM stores heights in 2 cm steps, so the nearest representable surface is −2,102 cm. The parser writes this height to gaps in MainMap landscape coverage while preserving the original seabed in `world_dem.png`. For display, it fills submerged cells connected to the map perimeter or to a fishing spot within 10 cm of the water plane. This leaves dry beaches below world zero and isolated depressions intact. It runs once on the full grid before filtering the five zoom levels. Tree retains its separate elevation data.

After parsing map locations, run `palworld dem --area MainMap --stage stitch` and then `palworld dem --area MainMap --stage tiles` with the extracted landscapes available. Include `processed/fishing_spots.json` for the isolated river surfaces. Import the 341 generated tiles to `frontend/static/maps/dem/mainmap`. The terrain and hillshade sources read the same tile set. The feathered Sunreach plane uses `MAIN_MAP_SEA_LEVEL_CM` with the scenery layer's current vertical scale.

## Performance and appearance

Scenery uses the original mesh immediately. When a distant copy needs less detail, a module worker uses Meshoptimizer to reduce the triangle count with a relative error limit of 0.012 and locked borders. A reduction smaller than 20% is discarded. Epic keeps full geometry. Small mixed batches stay together to avoid extra calls. Geometry disposal evicts the corresponding reduced buffers. Closing the map or switching streams terminates the worker. Camera motion updates only the visible prefix of each instance buffer. Loading responses share one rebuild per animation frame.

The daylight direction is fixed in map space for terrain relief, scenery, structures, objects and Pals. The custom shader accounts for nonuniform scaling, including under overhangs. It blends fog in the map raster's display colour space. The distance blur is a screen-space approximation limited to the upper part of a tilted view.

## Verification

Run `bunx vitest run src/lib/components/map` from `frontend` for projection, overlay interaction, blur, asset, worker lifecycle and batching regressions. For a desktop timing comparison, use `/map?bench` with the same resolution, tier and camera stops. Let the workers finish before recording warm samples.

The 1.1 asset audit found 624 of 757 scenery models eligible for reduction. A separate CPU replay used MapLibre's Mercator transform at 1440 × 900, high quality, bearing 0 and zoom 3 with a 72° pitch. It ran the size, distance and clip tests on all stream runs, then counted triangles for the same retained copies before and after the detail split. It used a half-width of 720 divided by world size and did not simulate tile streaming or bucket selection.

| View | Copies | Full triangles | With detail selection |
|---|---:|---:|---:|
| MainMap mountain | 19,059 | 31,431,708 | 11,942,220 |
| World Tree watchtower | 5,419 | 13,179,676 | 8,593,627 |

These counts measure submitted geometry in the replay. Actual frame times also depend on fill rate, streaming, draw calls and the device. Chromium and Firefox could not launch in this sandbox. A Mesa offscreen GLES test compiled the scenery shaders and rendered full, reduced and fogged variants of a real cliff. A projection sweep compared all 17 travel markers against their portal matrices for 1,088 camera configurations.

The built worker reduced `SM_Cliff_Formation_6_25a3fe` from 1,702 to 840 triangles. At a 64-pixel viewport, the foreground masks overlapped by 99.26% (intersection divided by union). Median times over five batches of 300 isolated Mesa llvmpipe draws were 280.64 ms for the original and 141.02 ms for the reduced cliff. This synthetic single-mesh measurement excludes the map compositor and does not predict desktop FPS.

## Model scale and multi-surface verification

The **Use in-game model sizes (1×)** switch in the 3D display options uses the extracted sizes of Pals, statues, towers and relics and clears the display-only Pal height offset. Turning it off restores the user's enlarged sizes and height. This preference is stored with the other map quality settings.

The watchtower statue is a separate blueprint part at an offset from the actor. Elevated travel markers follow that part's translated pivot, including the chosen display scale. The beam continues to mark the actor origin. The saved coordinates are unchanged. A second MapLibre transform sweep tested each of the 17 World Tree travel points at four zooms, four pitches and four bearings with three combinations of model sizes. Of 3,264 projections, 3,028 landed on screen. The maximum on-screen discrepancy between the marker and the composed statue translation was 0.048 CSS pixels at 1440 × 900.

The offscreen check covered two watchtower angles, snow cliffs and the mainland mountain. It used the terrain height tiles, raster, actual instance matrices, indexed geometry and scenery shader with a software GLES renderer. It used a simplified ground grid and a solid diagnostic material for travel models. The check excludes MapLibre compositing, game shaders and live GPU timing. Medium and higher tiers add a mipmapped detail texture to break up stretched cliff faces. Its neutral average avoids changing distant colours.

The development benchmark now selects its camera tour by area, with a MainMap Sunreach stop and dedicated World Tree stops at the centre, stacked platforms, watchtower and snow. It samples completed map render events and restores Three.js counter settings when the tour finishes.


## Sunreach regression coverage

`scene/sunreach.real.test.ts` selects the sky bosses by spawner ID and identifies the watchtower by its English display name. The overlay interaction test replays a MainMap transform at zoom 4.3, pitch 72° and bearing 180°. At 1440 × 900, the ElecSnail marker is near (517, 184) and a click at the former sea-level point (531, 490) must miss. Keep this test independent of the World Tree travel-point checks.
