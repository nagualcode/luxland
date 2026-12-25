# Roadmap

What exists, how sure we are of it, and what is missing. The evidence is in [docs/CIRCUIT.md](docs/CIRCUIT.md).

## How exact is it?

| Part | Against what | How close |
|---|---|---|
| Colour of a note | the emulation we measured | 0.2 to 0.45 dB per third octave (median of every tone) |
| Fading | the same | 0.15 to 0.35 dB |
| Attack | the same | 0.3 to 1 dB in windows of 5 ms |
| Chords as the plug-in opens, chorus and all | the same | 0.35 to 0.6 dB, which is what the source differs by from itself when its chorus is begun elsewhere; Harpsichord and Clavichord 0.8 to 1 dB |
| When each note of a chord begins | the same | to 0.1 ms while voices are free; roughly after that |
| Any of this | the instrument itself | not known |
| The names, the presets | the records people have in mind | not known; they are ours |

## Next

- Listen, with players and with a real unit. Everything above is measurement; none of it is an ear.
- Half-pedalling: the dampers are either on or off.
- A standalone application.
- Mac and iPad app (AUv3), once the desktop has been lived with.
- User presets inside the window. For now the host keeps them.
