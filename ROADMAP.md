# Roadmap

What exists, how sure we are of it, and what is missing. The evidence is in [docs/CIRCUIT.md](docs/CIRCUIT.md).

## How exact is it?

| Part | Against what | How close |
|---|---|---|
| Colour of a note | the emulation we measured | 0.2 to 0.4 dB per third octave (median of every tone) |
| Fading | the same | 0.2 to 0.4 dB |
| Attack | the same | 0.3 to 1 dB in windows of 5 ms, the harpsichord 2 dB |
| Chords, the order in which notes begin | the same | the same to about 0.1 ms, as long as fewer than sixteen (or ten) notes are in use; roughly after that |
| Chorus | the same | as close as it is to itself, begun a moment later |
| Any of this | the instrument itself | not known |
| The sixteen names, the presets | the records people have in mind | not known; they are ours |

## Next

- Listen, with players and with a real unit. Everything above is measurement; none of it is an ear.
- Half-pedalling: the dampers are either on or off.
- A standalone application.
- Mac and iPad app (AUv3), once the desktop has been lived with.
- User presets inside the window. For now the host keeps them.
