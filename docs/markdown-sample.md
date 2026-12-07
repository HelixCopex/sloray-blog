# Riverside observation notes

Just after dusk, only the water was audible under the bridge. Ten minutes later, the first
night heron landed on the east bank. The **landing point** and the *direction it came from*
can be recorded on the spot. ~~The first distance estimate~~ is left for a second check the
next day. The original record is kept below so that it can be compared item by item with the
[observation table](#observation-table).

## Field notes

> Looking toward the bridge lights, the distant branches resemble a row of motionless birds.
> Step back into the shade first, wait for your eyes to adjust, and count again.
>
> > A companion downriver saw a third dark spot swaying in the wind and identified it as a
> > dead branch.

The first call came from the left bank.\
The second had already reached the south side of the bridge.

> [!TIP]
> Record ten seconds of ambient sound first, then report the station and the time. On
> playback, those ten seconds separate the water noise in the background.

### Checking the equipment

- [x] Bring the binoculars
- [ ] Organize the recordings
  - [x] Mark the time of the first call
  - [ ] Identify the echo under the bridge
- Spare equipment
  - Pencils and a ruled notebook
  - Two batteries

#### Supplementary steps

1. Correct the start time of the recording against the watch.
2. Replay the east-bank recording.
   1. Listen first for the short calls within the water noise.
   2. Then compare them with the west bank at the same moment.
3. Enter only the calls you can distinguish in the table.[^count]

##### Recording units

Time is precise to the minute, distance is in meters, and direction follows the left and
right banks as you face downriver.

> [!NOTE]
> This session keeps the sampling units of the old table. Water surface area is recorded as
> m<sup>2</sup> and dissolved oxygen as O<sub>2</sub>.

# Observation table

Bird species and notes are left-aligned, bank is centered, and count and distance are
right-aligned. The vertical bar in the third row belongs to the station name.

| Species | Bank | Count | Distance (m) | Recording | Notes |
| :--- | :---: | ---: | ---: | :--- | :--- |
| Night heron | East | 3 | 18 | `east-bank-1920-field-recording.wav` | Two perched on the same branch |
| Little egret | West | 12 | 105 | `west-bank-1935-field-recording.wav` | Flew downriver after the bridge lights went out |
| Grebe | South | 1 | 7 | `south-bank-1950-field-recording.wav` | South of the bridge\|in the reeds |

> [!IMPORTANT]
> **Only visually confirmed individuals enter the count column.** For calls heard at
> neighboring stations in the same minute, check them against the
> [supplementary steps](#supplementary-steps) first, then decide whether they came from the
> same bird.

## How to calculate the mean observation distance

The three distances in the table are $d_1=18$, $d_2=105$, and $d_3=7$ meters. Each station
counts once, so the sample size is $n=3$.

$$
\bar{d} = \frac{1}{n}\sum_{i=1}^{n} d_i
        = \frac{18 + 105 + 7}{3}
        \approx 43.3\,\mathrm{m}
$$

To calculate the mean distance per bird, weight by count. In the formula below, $c_i$ is the
number of visually confirmed birds at that station; the west bank, with more little egrets,
has a larger effect on the result.

~~~math
\bar{d}_{\mathrm{bird}}
  = \frac{\sum_{i=1}^{n} c_i d_i}{\sum_{i=1}^{n} c_i}
  = \frac{3\times18 + 12\times105 + 1\times7}{16}
  \approx 82.6\,\mathrm{m}
~~~

## Raw data

In the recording filenames, `-` separates the bank from the time. The asterisks in
`**raw record**` must remain visible.

```json
{
  "station": "east-bank",
  "note": "The first night heron landed on a branch above the water just after the lights on the eastern end of the bridge went out.",
  "count": 3
}
```

```
19:20  east of bridge  water calm
19:35  west of bridge  wind rising
```

> [!WARNING]
> A gust covers the bird calls in the first five seconds of the west-bank recording. When
> judging the time of the first call, play it back together with the east-bank track.

## How the two banks cross-check records

A first listen can establish only the direction. We follow the diagram from the call to the
landing point and leave birds we did not see clearly in the recording notes.

```mermaid
flowchart TD
    accTitle: From bird call to observation record
    accDescr: After hearing a call, find the landing point; count visually confirmed individuals in the observation table and note the rest as recording notes.
    hear["Hear a bird call"] --> see{"Landing point seen?"}
    see -->|Yes| count["Enter in observation table"]
    see -->|No| note["Add a recording note"]
```

The same night heron may be seen from both banks. Below is how the first duplicate record was
merged that evening.

```mermaid
sequenceDiagram
    accTitle: Two banks reconcile the same night heron
    accDescr: The east bank sends the observation time, the west bank confirms the direction from the recording, and the east bank merges the duplicate record.
    participant E as East bank recorder
    participant W as West bank recorder
    E->>W: 19:20, night heron flying south of the bridge
    W-->>E: Recording time matches, direction also south of the bridge
    E->>E: Merge the two records
```

> [!CAUTION]
> When a night heron perches on a low branch, record it from the path. Stepping into the
> reeds may flush the whole group and cause birds you just counted to be counted again.

---

# Reading check

![The still-ray mark, a bent ray around a central point on a circular ground](/favicon.svg){width=64 height=64}

<details>
<summary>Expand the on-site shorthand</summary>

By the time the moon rose, the color of the river was no longer visible; the last line in the
notebook said only "heard wings beating the water."

</details>

- Paste the full text into the body editor for a post or standalone page and open the split
  preview. The image should appear square and the size markers should disappear.
- View the observation table and the long code line at phone width. When content is too wide,
  horizontal scrolling should stay inside the component and the paragraph below should still
  wrap within the screen.
- Switch between light and dark on a public page and check that quotations, table headers,
  code, and completion states remain legible. Move focus with <kbd>Tab</kbd> and press
  <kbd>Enter</kbd> on "Expand the on-site shorthand" to expand and collapse it.
- The "Observation table" entry in the table of contents should point to the matching
  heading. A body footnote should jump to its note, and the arrow at the end of the note
  should jump back to the citation.
- The subscripts in "How to calculate the mean observation distance" should sit close to the
  inline variables, and the numerator, denominator, and summation limits of the two
  independent formulas should be clearly distinguishable. When the window narrows, a long
  formula should scroll horizontally within its own area.
- The five alert types — note, tip, important, warning, and caution — should each have their
  own icon and text label. An ordinary quote should keep two levels of quotation. The 2 in
  "Recording units" should appear as a superscript and a subscript.
- "How the two banks cross-check records" contains a branching flowchart and a sequence
  diagram with two recorders. The split preview and the public page should show the same
  nodes, direction, and English labels.
- The three bare addresses below should each become a complete link. The canonical link uses
  reference style.[GitHub Flavored Markdown specification][gfm]

https://github.github.com/gfm/ · www.example.org · recorder@example.org

[gfm]: https://github.github.com/gfm/
[^count]: A bird that calls twice in a row still counts as one. Counts in the table come from
visual confirmation.
