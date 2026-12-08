# fossify musicplayer — tab bar interactive (7cbda366)

- tracks-view: main screen renders with media row ("tone-1" found in the
  music library — real media store scan working) plus bottom tab strip
  Playlists/Folders/Artists/Albums/Tracks.
- tab-switched: after real-clicking the Tracks tab the selection highlight
  moved (Folders -> Tracks), inputdbg `touch x=297 y=309 a1 claimed=true`.
- Remaining gaps: content list body does not populate (measure-collapse
  leaf on the list plus media cursor depth), layout vertically compressed
  (measure leaf), album art content://media/external/audio/albumart lookup
  returns null fd (correct-ish failure when no art exists, but should throw
  FileNotFoundException instead of returning null — Glide log noise).
