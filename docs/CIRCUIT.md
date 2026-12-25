# Luxland: the engineering record

What is in here, where every number comes from, how well it fits, and what is missing. The guide book is the [README](../README.md).

Evidence tags:

| Tag | Meaning |
|---|---|
| [MEASURED] | read off sound by us, with the tools in `tools/` |
| [MAN] | an owner's manual or service notes (§9) |
| [PRESS] | reviews of the time, interviews, players' accounts (§9) |
| [INFER] | deduced, not observed |
| [DESIGN] | a decision of ours |

Nobody has listened to this document. Where it says *checked*, a program compared numbers.

## 1. What was measured, and what was not

The subject is Roland's *structured adaptive* synthesis: the piano modules and stage pianos of 1986 to 1989. It is an additive method. An acoustic or electric piano was analysed at the factory, and what a note needs was stored as a small number of parts, each with a waveform, a pitch and envelopes of its own that depend on the key and on the velocity continuously, without the switching of a sampler [MAN, PRESS].

We had no instrument on the bench. What was measured is the **sound that comes out of an emulation of one**: [rdpiano](https://github.com/giulioz/rdpiano) by Giulio Zausa, built unmodified in a folder of its own and used as a black box, notes in and samples out. This matters in both directions:

- Luxland contains **no code** from that project (it is under the GPL, Luxland is under MIT) and **no data** from any ROM. What it contains is `assets/atlas.bin`: frequencies, levels, phases and speeds of decay that `tools/listen.py` estimated from sound, much as one would from a recording. The bench that links the two is not in this repository.
- Whatever the emulation gets wrong, Luxland gets wrong too. Against a real unit nothing here has been checked.

The engine was written from what the measurements showed, not from how the machine is built. It has partials and envelopes where the original has wave tables and chips.

## 2. What the sound turned out to be [MEASURED]

1. **Parts.** Over all velocities a note of any tone spans ten dimensions at most: it is the sum of no more than ten things whose balance moves. (The brochures say ten waveforms per note [PRESS].)
2. **Each part fades in straight lines in decibels**, bending a few times, always at the same moments. Playing harder moves the whole line up; its shape hardly changes.
3. **Level against velocity** is a smooth curve for every part, steeper for the higher ones. There is no threshold and no crossfade anywhere. That is most of what one hears as playability.
4. **Pitch.** Every part has a pitch of its own, a cent or a few apart, different on every key. In the grands those differences are the slow movement of a held chord. In most of the electrics they are zero.
5. **The house pitch** is 7.97 cents above A = 440 (A = 442.0). Luxland takes that away and puts the orchestra's A on a control.
6. **Zones.** Neighbouring keys share a recipe within 0.1 to 0.3 dB, mostly three or four of them, sometimes one, sometimes thirteen. There are 428 zones for the sixteen tones.
7. **Like a tape.** Inside a zone everything that belongs to the waveforms, attack included, runs faster on a higher key; the envelopes do not. All partials set out from one moment, 0.2 to 0.6 ms after the key.
8. **Dampers** are a constant number of decibels per second for each part.
9. **The same key struck again** under the pedal is added to what still rings, to within -78 dB.
10. **One after another.** Keys that go down in the same instant do not begin in the same instant: each waits 0.40 ms for the one before it, and a key that comes up costs 0.12 ms. Once every voice has been used (16 of them for tones at 20 kHz, 10 at 32 kHz, as the service notes say [MAN]) it is 0.7 to 1.05 ms, depending on the tone, after a first wait of 0.35 ms, and a voice whose note was held for more than about half a second counts as used from then on. A player at a keyboard will not notice. A chord from a sequencer will: the octaves in it add up differently, by up to 12 dB for a single partial.

## 3. The model

```
velocity ─► level of each strand (12 points) ─┐
key ──────► its recipe (88 for every tone)     │
                                               ▼
     strands ≤ 18: a common fading, 12 bends, for up to 216 partials
     knock ≤ 56 grains: a sine that rises and dies, tied to a strand's level
                                               │
              chorus ► phaser ► tremolo ► lamp ► room ► volume, ceiling
```

- A **strand** is a group of partials with one pitch offset and one fading. Its level is written down for 12 velocities, its fading for 4, with the bends at the same moments; the engine draws straight lines in decibels between them, in time and in velocity.
- A **partial** is an arrow that turns once per period (a phasor). Eight are turned at a time. None goes above half the rate its tone had in the source (10 or 16 kHz), whatever the rate of the host.
- **Loose strands.** Two strings less than about a beat a second apart cannot be told apart by any window that is short enough to follow their fading. They are written down as one line whose phase is allowed to wander, which is what two beating strings look like from outside. How it wanders depends on the velocity, because the two answer it differently.
- **The knock** is what the strands leave unexplained in the first hundredths of a second: up to 56 short grains, each tied to the strand whose answer to the hand it shares. So the hammer gets brighter with the note.
- **The reception desk** (`dsp/desk.rs`) is §2.10: a queue, and sixteen or ten chairs. It decides when a note begins and nothing else; Luxland sounds 48 notes at a time.
- **Every key has a recipe of its own**, 1408 in all, although neighbours are close relatives (§2.6). The first version kept one per zone and moved it like a tape (§2.7). That got the notes right and the attacks of the neighbours less so: part of the thump does not follow the key. Beyond the 88 keys the last recipe is still moved like a tape.

## 4. How it was heard

First one key of every zone (`tools/atlas.py`, `listen.py`):

1. A note held for 6 to 14 s at velocity 127. Partials are peeled off a long look (5 s), then off what is left in shorter ones (0.7 s, 0.2 s). What a neighbour within a critical band covers by 37 to 44 dB is left out.
2. Partials that fade alike at two velocities (within 0.9 dB) form a strand.
3. Fadings and complex gains are fitted in turns, by least squares on the waveform itself, at four velocities. A strand may not be negative, and may not flicker.
4. Where a loud line is still missed, early or late, it is split off or set loose.

Then every key by itself, with the partials of its zone (`keys.py`, `recipe.py`, `knock.py`):

5. The tuning of each strand from the way its phase runs; fadings and gains once more.
6. Bends, levels at 24 velocities, and the moment each strand comes in, fitted the way the engine will play them, so that what goes to the knock is what the engine would really miss.
7. The knock, by matching pursuit on what is left at all 24 velocities at once.
8. The dampers, from a note released after 0.6 s.
9. Some keys do not take after the one their zone was heard by: a zone turned out to be two, or the tuning of a strand could not be followed. 427 of them were heard once more from nothing, as in the first round (`keys.py --fresh`), and the recipe that leaves less unexplained was kept.

`pack.py` leaves out partials that masking hides (`audible`) and writes one to three bytes per number.

## 5. How close it is

`tools/judge.py` plays both and compares.

Every third key from 21 to 108 at four strengths (30, 64, 100, 124), 1920 notes in all, without effects on either side. Medians for each tone:

| Tone | First 40 ms | 40 to 500 ms | Colour | Colour, later | Fading | Attack |
|---|---|---|---|---|---|---|
| Grand | −27 dB | −28 dB | 0.25 dB | 0.34 dB | 0.35 dB | 0.5 dB |
| Close Grand | −25 dB | −28 dB | 0.30 dB | 0.29 dB | 0.31 dB | 0.7 dB |
| Electric Grand | −23 dB | −28 dB | 0.25 dB | 0.24 dB | 0.25 dB | 0.5 dB |
| Harpsichord | −21 dB | −27 dB | 0.26 dB | 0.27 dB | 0.18 dB | 1.0 dB |
| Clav | −24 dB | −27 dB | 0.34 dB | 0.39 dB | 0.25 dB | 0.7 dB |
| Vibes | −25 dB | −31 dB | 0.23 dB | 0.19 dB | 0.22 dB | 0.6 dB |
| Tine | −23 dB | −31 dB | 0.27 dB | 0.24 dB | 0.26 dB | 0.7 dB |
| Glass | −27 dB | −34 dB | 0.20 dB | 0.21 dB | 0.15 dB | 0.3 dB |
| Velvet | −22 dB | −30 dB | 0.34 dB | 0.34 dB | 0.22 dB | 0.9 dB |
| Bell | −21 dB | −27 dB | 0.45 dB | 0.41 dB | 0.25 dB | 0.9 dB |
| Silk | −21 dB | −31 dB | 0.28 dB | 0.23 dB | 0.21 dB | 0.7 dB |
| Crystal | −26 dB | −32 dB | 0.24 dB | 0.24 dB | 0.19 dB | 0.3 dB |
| Parlour | −24 dB | −28 dB | 0.31 dB | 0.32 dB | 0.26 dB | 0.6 dB |
| Studio Electric | −21 dB | −28 dB | 0.25 dB | 0.22 dB | 0.25 dB | 0.7 dB |
| Clavichord | −25 dB | −27 dB | 0.29 dB | 0.35 dB | 0.23 dB | 0.5 dB |
| Mallets | −26 dB | −31 dB | 0.24 dB | 0.22 dB | 0.24 dB | 0.3 dB |

- *First 40 ms* and *40 to 500 ms*: how loud the rest is when one is subtracted from the other sample by sample. 0 dB would mean that they have nothing in common; −20 dB, that the waveforms are the same to within a tenth.
- *Colour*: how much the spectrum differs, on average over third octaves within 36 dB of the loudest (weighted as the ear does), 30 to 300 ms after the key; *later* from 0.4 to 1.6 s.
- *Fading*: how much the loudness differs, on average over windows of 25 ms, down to −45 dB.
- *Attack*: the same in windows of 5 ms and octaves, over the first 40 ms.

The colour is within 0.5 dB on 76 % of the notes and within 1 dB on 93 % (on 98 % of those from C2 to B6); the fading within 0.5 dB on 86 % and within 1 dB on 98 %. What is left is nearly all in the top octave and under the lowest notes, where the source has a noise of its own 40 dB and more below the note. That noise is left out.

At the rates of a host (44.1, 48 and 96 kHz), brought back to that of the source, the numbers are the same: tried on six notes. Held notes, seven of them, stay within 0.5 dB for four seconds, 1 dB for eight and mostly 2 dB for twelve.

**With everything on**, as the plug-in opens (chorus and lamp), chords in both: over twelve seconds of a progression the average level of a third octave differs by 0.35 to 0.62 dB (the Harpsichord 0.98, the Clavichord 0.83). The source against itself, begun at another moment of its chorus, differs by 0.33 to 0.67. The width (side against middle) agrees to 0.2 dB.

## 6. Around it

- **Chorus** [MEASURED]. One delay line with two taps that swing against each other in straight lines; their difference is added on one side and taken away on the other, so mono hears next to nothing of it. Not nothing: one side is one of the source's samples late (50 µs at 20 kHz), which leaves a shimmer at the top of the mono sum; and the delays are read between two samples, which takes about 1 dB off above 6 kHz. Both are in ours. At rest 5.15 and 5.90 ms; the swing grows from 0 to 4.5 ms with the depth, a little faster than in proportion. Dry 0.962, each tap 0.95; the sum of it all is 4.7 dB louder than the note alone, which we take away again, so that the control changes the width and not the loudness [DESIGN]. The period at the setting the plug-in opens with is 3.04 s (tones that run at 20 kHz) and 1.90 s (32 kHz): the delays scale the same way, and so do ours. Detune at the default ±5 cents. The published service data describe the same law with a period of 2700 to 175 ms [MAN].
- **Tremolo**: antiphase between the sides [MAN], sine [MEASURED], 0.3 to 9 Hz here.
- **Phaser**: a phaser came with the later stage models [MAN]. Ours is our own: four first-order stages a side, 260 Hz to 2.3 kHz, a quarter of a turn between the sides [DESIGN].
- **Lamp**: a bell at 350 Hz, Q 0.2, +8 dB at 100 %. The reference puts it after the effects to make up for the output stage; so do we [MEASURED], but on a control.
- **Room**: our own (`dsp/space.rs`): 17 ms of waiting, four all-passes a side, eight delay lines in a Householder loop, four of them swaying. Off when the plug-in opens [DESIGN].
- **Bright** asks the strands for the balance of a harder or softer hand (up to 42 velocity steps) at the same loudness, plus a gentle tilt; **Body** and **Punch** act on the strands under 1.35 octaves over the fundamental and on the grains. The names of these controls, and *Stretch*, were chosen after the editing parameters of the later stage piano: Punch, Tightness, Body, Brightness, Auto Bend, Stretch [PRESS].

## 7. Presets and what they allude to

The sixteen *Residents* are the tones as measured. The others are settings of ours, made after descriptions, not after recordings: none of them has been compared with a record. What stands behind them, with how sure we are:

| Preset | What it has in mind | How sure |
|---|---|---|
| Slow Dance, Last Dance | the chorused digital grand of late eighties ballads | the general sound of the period, no record in particular |
| The Ferry Home, Morning Show | a grand with an FM electric piano under the same keys | players describe layering exactly these two [PRESS] |
| Midnight, Honestly | Bonnie Raitt, *I Can't Make You Love Me* (1991) | one claim on a players' forum, not confirmed |
| Large Spectacles | Elton John, *Reg Strikes Back* (1988) and *Sleeping with the Past* (1989) | the module is credited to him for these years [PRESS]; which preset, on which song, is not known |
| Rooftop Grand | the electric grand tone, as used around Peter Gabriel (*Passion*, *Us*) and Tony Banks (*Bankstatement*) | they are listed as owners [PRESS]; the tone is our guess |
| Rubber Shoes | Charly García, *Filosofía barata y zapatos de goma* (1990) | listed as an owner in those years [PRESS]; the tone is our guess |
| Warehouse at Five | the hard piano of early house records | the maker's own articles say these modules were used there [PRESS] |
| Suitcase, Open; Just the Way It Went; Two in the Morning; Quiet Storm | the stage electric pianos of the seventies, with stereo tremolo, phaser, chorus | reviews name seventies pop and soul as what these tones were made for [PRESS] |
| Hotel Bar, 1962 | jazz vibraphone with the motor on | the same [PRESS] |
| Thirteen Black Cats; Powdered Wig; The Man in the Grey Coat; Sunday Best | clav funk; baroque pop; spy films; gospel | genres |
| Weather | nothing | ours |

## 8. Real time

On one core of a 2.1 GHz server, at 48 kHz: five notes of the Grand take 1.3 to 2 %, twenty with the pedal down 3.3 to 4 %, two residents under ten notes 3 %, the Velvet 1.1 to 1.5 %. Nothing is allocated, locked or read while it plays (a test counts), subnormals are flushed, and an engine with nothing ringing stops and gives exact zeros.

## 9. Sources

- Roland MKS-20 owner's manual (Internet Archive): eight tones, equaliser, chorus and tremolo in 15 steps, keys 15 to 113, soft and expression pedals.
- [PicoVintageSynthCollection, PicoFaceRD](https://github.com/Michi71/PicoVintageSynthCollection), whose README quotes the service notes: 16-bit converter, output pole at 4 kHz, 16 voices at 20 kHz or 10 at 32 kHz, order equaliser, chorus, phaser, tremolo; chorus period 2700 to 175 ms; tremolo 0.476 to 7.69 Hz, antiphase.
- [Roland MKS-20](https://en.wikipedia.org/wiki/Roland_MKS-20), Wikipedia: ten waveforms per note, more than thirty zones; players.
- [*Structured Sound*](https://www.muzines.co.uk/articles/structured-sound/1825), Electronics & Music Maker, September 1986, and [*Born Again*](https://www.muzines.co.uk/articles/born-again/5676), Sound On Sound, October 1989: how the tones were described when they were new, and the editing parameters.
- Players and credits: [Genesis Gear Revelation](https://genesisgearrevelation.miraheze.org), [Equipboard](https://equipboard.com/items/roland-mks-20), [Music Player Network](https://forums.musicplayer.com/topic/68441), [Roland Articles](https://articles.roland.com), Gearspace.
- Patents: we found none that describes this method as such. Related: US 4,715,257 (Hoshiai and Endo, Roland, interpolation between stored waveforms), US 4,961,364, US 4,301,704.
- Julius O. Smith, [*Physical Audio Signal Processing*](https://ccrma.stanford.edu/~jos/pasp/), for the all-passes and the loop of the room.

Trademarks belong to their owners and are used here to say what was studied. Nobody named above has seen, made or approved this.

## 10. What is missing

- A real unit. A dozen notes from one, at three velocities, would say how far the emulation, and with it Luxland, is off.
- An ear. Everything above is measurement.
- The noise of the converter and of the output stage: left out on purpose, not measured.
- Everything below 24 Hz: the source has a little of it in some attacks, and nobody will hear that it is gone.
