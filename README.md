# Luxland

*A small, well-lit country of digital pianos. Population: sixteen. Bring your own keyboard.*

<a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
</a>

AU · VST3 · CLAP. macOS, Windows and Linux.

![Luxland by day](docs/screenshot.png)

## What is it, exactly?

There was a time, somewhere in the second half of the nineteen eighties, when a piano on a record stopped being a large wooden object in a room and became something cleaner. It was in tune in a way pianos are not. It shone a little. It knew exactly how hard it had been hit and changed its colour accordingly, without a seam anywhere. It sang the ballads, it paid for a great many hotel rooms, and then the sample libraries arrived and it was asked to wait outside.

Luxland is where it went. Sixteen residents: grands, electrics, two clavs, a harpsichord, some vibes. They are not recordings, and there is no synthesiser with a hundred knobs behind them either. Each note is a handful of **strands**: families of partials that sit on one pitch and fade together, each with its own answer to the hand and its own few cents of disagreement with the others. On top of that, for a few hundredths of a second, there is the **knock**. That is the whole trick. The disagreement is what makes it sound expensive.

All of it was measured, note by note and strength by strength, and is played back as arithmetic. What was measured, how well it fits and what is a guess is written down in [docs/CIRCUIT.md](docs/CIRCUIT.md).

## Getting there

| System | What to do |
|---|---|
| macOS | Unzip, run `./install.sh` (or copy `Luxland.component` / `.vst3` / `.clap` into `~/Library/Audio/Plug-Ins/…`). If macOS objects to an unsigned stranger: `xattr -cr ~/Library/Audio/Plug-Ins/Components/Luxland.component` |
| Windows | Copy `Luxland.vst3` to `C:\Program Files\Common Files\VST3` and/or `Luxland.clap` to `C:\Program Files\Common Files\CLAP` |
| Linux | Copy `Luxland.vst3` to `~/.vst3` and/or `Luxland.clap` to `~/.clap` |

It is an instrument: put it on a MIDI track. In Ableton Live it appears under Plug-ins → Jardim Sonoro → Luxland. No visa is required, and nothing phones home.

## First light (in five minutes)

1. Load it. You are in the capital, **Grand**, in broad daylight.
2. Play one low note softly, then hard. Watch the hills: the near ones are the fundamental, the far ones the highest partials. Hard notes light up the far ones. They also go dark first.
3. Hold a chord with the pedal and do nothing. The slow movement is not an effect. The strands are out of tune with each other by a cent here and there, on purpose, differently on every key.
4. Now it is an effect as well: drag **Chorus** to the ground and back up. That is half of the decade.
5. Touch the **+** next to the name and choose *Crystal*. Drag the sun on the line between them. You are now allowed one key change.
6. Touch the name in the sky for the other presets. Start with *The Ferry Home*.
7. Touch the small sun in the corner. It gets late, and then it is night. Nothing changes but the light.

## The view, explained

The picture is not decoration, although it does not mind being taken for it.

- **The hills are the tone.** From left to right, the keyboard; from front to back, the partials from the fundamental up. How high a ridge stands over a key is how loud that part of the tone is there. Every resident has a landscape of its own, and two of them under the same keys share one.
- **A note raises its ridges and lights them**, each as loud as it really is at that moment.
- **The sun** stands as high as you are loud, and sways with the tremolo. If somebody else has moved in, there are two of them. Its halo is the size of the room.
- **The horizon glows** while the sustain pedal is down.

Below, on the ground, everything one can take hold of is a sun on its way across: up or to the right for more, Shift for small steps, a double click for where it was. The name gives way to the value while your hand is near.

**At noon, a sound is as it was measured.** That is what the small mark at the top of an arc says.

| Sun | What it does |
|---|---|
| Body | The fundamental and its neighbours, more or less of them. |
| Bright | The colour of a softer or a harder hand at the same loudness. It is not a filter: it asks the strands what they would have done. |
| Punch | The knock. Down: no hammers, only what they left ringing. |
| Release | How long a released key takes to stop, from a quarter of the measured time to four times. |
| Chorus | Two hands moving against each other, one on each side. In mono it all but disappears, which engineers appreciated. |
| Phaser | Four stages a side, a quarter of a turn apart. |
| Tremolo | Walks the sound from one side to the other. The mod wheel does it too. |
| Space | The room behind the piano. |
| Volume | It is the volume. |

The three dots bring out a second row, each sun under the one it belongs to:

| Sun | What it does |
|---|---|
| Lamp | The broad warmth in the middle that records have and converters have not. Down: straight out of the machine. |
| Stretch | How far the ends of the keyboard are stretched. Noon is as measured, down is equal temperament to the last key. |
| Touch | How your hand reaches the hammer, from heavy to light. |
| Bend | Range of the pitch wheel, 0 to 12 semitones. |
| Rate, Rate, Rate | How fast the thing above it moves. |
| Decay | How long the room takes to forget. |
| Pitch | The orchestra's A, 430 to 450 Hz. |

And in the sky: the preset, a small sun that changes the hour, and **Panic**, which silences everything at once. No virtual keyboard. You have one.

## The residents

| Resident | About |
|---|---|
| Grand | The capital. Broad, polished, and slightly in love with itself. |
| Close Grand | The same family, one chair nearer. Brighter, and it hears everything you do. |
| Electric Grand | A grand that was wired for a stadium and has never quite come home. |
| Harpsichord | Plucked, precise, dressed for a portrait. |
| Clav | Short sentences, sharp elbows. |
| Vibes | Metal, air and patience. |
| Tine | Round below, a small bell on top when you mean it. |
| Glass | Clear all the way down. |
| Velvet | The oldest of the electrics: warm, a little hoarse, good company. |
| Bell | More bell than note at the top, more note than bell at the bottom. |
| Silk | Two electrics that finish each other's sentences. |
| Crystal | The modern one. Bright without being loud. |
| Parlour | A grand in a smaller room. |
| Studio Electric | An electric grand with the lid down and the tape running. |
| Clavichord | The clav's cousin. Quieter, and twice as stubborn. |
| Mallets | Vibes with harder sticks. |

## The presets

Forty-four of them. They live inside the plug-in, behind the name in the sky.

| Category | What to expect |
|---|---|
| Residents | All sixteen, exactly as measured. |
| Evenings | Ballad grands, alone and in company: *Slow Dance, Last Dance*, *The Ferry Home*, *Midnight, Honestly*, *Credits Roll*, *Letter in Pencil* |
| Lamplight | The electrics, with whatever used to be plugged in after them: *Two in the Morning*, *Suitcase, Open*, *Just the Way It Went*, *Glass Slipper*, *Quiet Storm*, *Rain on the Skylight*, *Cardigan* |
| Daylight | Up-tempo: *Large Spectacles*, *Warehouse at Five*, *Rooftop Grand*, *Rubber Shoes*, *Sunday Best*, *Morning Show* |
| Curiosities | *Thirteen Black Cats*, *Ladder, Walked Under*, *Powdered Wig*, *The Man in the Grey Coat*, *Hotel Bar, 1962*, *Broken Music Box* |
| Weather | Pianos that have stopped being pianos: *Fog, Then Sun*, *Aurora*, *Permafrost*, *Snow Light* |

Changing the preset silences the last one, so nobody follows you into the next song.

## Suggested itineraries

- **The ballad, first class.** *The Ferry Home*, left hand in octaves, one long pedal per bar. Save the top octave for the last chorus.
- **The ballad, second class.** *Midnight, Honestly*, no left hand to speak of.
- **Five in the morning, somewhere with a concrete floor.** *Warehouse at Five*, one bar, three chords, two of them the same shape. Loop it until it means something.
- **A television theme with a trench coat in it.** *The Man in the Grey Coat*, minor ninths, leave gaps for the footsteps.
- **The seventies, on the inside lane.** *Just the Way It Went*, and do not play any fast notes.
- **A funk record.** *Thirteen Black Cats* and both hands. The left one is the drummer.
- **Nothing in particular.** *Permafrost*, sustain pedal, two notes. Come back after lunch.

## At the pedals

| Controller | What it does |
|---|---|
| CC 64 | Sustain |
| CC 66 | Sostenuto: keeps the keys that are down when it is pressed |
| CC 67 | Soft |
| CC 1 | Tremolo |
| CC 11 | Expression. A pedal that has only ever said zero is taken for one that is not there. |
| CC 120, CC 123 | Silence at once; all keys up |

The same key struck again under the pedal adds to what is still ringing, as it should. Forty-eight notes at a time; when there are more, the quietest leaves, and shuts the door gently.

## Questions occasionally asked at the border

**Is it a sample library?** No. There is no recording in it, not even a short one. There is a table of frequencies, levels, phases and speeds of decay, smaller than a photograph of a piano.

**Is there AI in the sound?** No. There is arithmetic, and a certain amount of light.

**It is too clean.** Yes.

**It is too in tune.** It is not. Look at the strands: they disagree by a few cents on every key. You are being flattered, which is different.

**Why does the chorus all but disappear in mono?** Because what is added on one side is taken away on the other. It was a considerate decade in some respects.

**Is it affiliated with anybody?** No. It is not made, sponsored or approved by any manufacturer of musical instruments, and there is no recording and no memory chip of theirs in it.

**Which hits is it on?** It would rather not say. Play the first four presets of *Evenings* in order and you will have your suspicions.

## Building from source

```
cargo test --release --lib --no-default-features --features rt-paranoid
cargo truce install --au2 --user     # or --vst3 / --clap
```

Rust, [truce](https://crates.io/crates/truce) and egui. Some of the furniture:

```
src/dsp/            the sound, one file per stage
src/ui/             the window
assets/atlas.bin    what was measured
assets/font/        lettering (a subset of an open typeface) and its licence
factory/            the presets, as text
tools/              how the atlas was made, and how it is judged
docs/CIRCUIT.md     the engineering record
```

`cargo run --release --no-default-features --bin luxland-render -- play out.wav "The Ferry Home" evening` plays a phrase without a host.

Found something that sounds wrong? Open an issue with the preset, the key and how hard you played. Pull requests are welcome; so are postcards.

## Licence

MIT, Jardim Sonoro. The lettering is a subset of Outfit, under the [SIL Open Font License](assets/font/Outfit-OFL.txt).
