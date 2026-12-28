# Pokestone design

Pokestone is a card game on a lounge table in a Pokémon Center. Every screen is a place in that lounge, drawn at full viewport, never a web page with panels.

## 1. Places

| Screen | Place | Primary action |
|---|---|---|
| Register (4 steps) | Pokémon Center lounge: Welcome → Trainer Select → Nickname → Secret Key | One decision per step |
| Login | The same lounge, returning-trainer key plaque | Unlock |
| Play (`hall`) | Deck tray on the left, mode and arena on the right | Round Play button |
| Shop | Packs standing on the counter | Open or buy a pack |
| Pack opening | Pack and pedestal, then five cards on the table | Flip, tap a card to read it up close, then claim |
| Collection (`decks`) | An open book with class bookmarks, deck list on the right | Save deck |
| Match | Board painted for the chosen arena | End turn |
| Mulligan, Discover, Choose One, result | Straight over the dimmed board, no paper dialog | One stone button |

## 2. Materials

Four materials, defined once in `apps/web/src/theme.css` and drawn with the painted pieces in `apps/web/public/ui`. Nothing else is used as a surface.

- **Pokémon Center Lounge** (`.pk-hall`): hand-painted Pokémon Center lounge background (`/scenes/hall.webp`) with crimson arches, glowing healing alcoves, and soft edge vignette so foreground controls hold strong contrast.
- **Wood** (`.pk-wood`): dark walnut with a forged metal rim. Holds controls and lists.
- **Paper** (`.pk-paper`): only for things that are paper: card text, book pages, the key scroll.
- **Metal** (`.pk-metal`): gold rims, sockets, medallions.

## 3. Colour roles

| Token | Value | Use |
|---|---|---|
| `--pk-ink` | `#2a170a` | Text on paper |
| `--pk-ink-soft` | `#5b3a1c` | Secondary text on paper |
| `--pk-cream` | `#fff1cf` | Text on wood |
| `--pk-cream-soft` | `#dcc299` | Secondary text on wood |
| `--pk-gold` | `#f2c14e` | Rims, selected state |
| `--pk-mana` | `#2f8fe8` | Mana, mode controls |
| `--pk-ready` | `#7ae054` | Playable, ready, valid target |
| `--pk-danger` | `#c5301f` | Health, errors, enemy target |

## 4. Type

- Display and numerals: Lilita One, outlined. Titles, buttons, card names, stats.
- Korean: Jua for display, Gowun Batang for body. Words are not split across lines.
- Body: Crimson Pro. Card text and explanations, 14px or larger outside cards.
- Monospace only for the secret key and room code.

## 5. Components

- `.pk-btn`: carved gold button. One per screen region. `.pk-btn--stone` is the quiet variant.
- `.pk-play`: large round Play medallion.
- `.pk-ribbon`: screen or section title.
- `.pk-bar`: bottom bar with navigation, gold and trainer.
- `.pk-stepper`: four-step onboarding progress rail inside `.pk-socket`; completed steps allow jumping back.
- `.pk-guide`: compact non-blocking in-game starter guide strip above `.pk-stage` guiding new trainers through Welcome Packs → Auto-Build Deck → First Practice Match, hidden once completed or skipped.
- `CardView`, `MinionToken`, `HeroMedallion`: game pieces, the same art and frame everywhere.

Layout: full-viewport cover (`.pk-hall`, `100dvh`, fixed header + scrolling `.pk-stage` body + fixed footer); the bottom bar is fixed in flow; only lists inside a place scroll. Each onboarding step centers a single bounded focal group inside `.pk-stage`. On a phone held sideways the bar shrinks and a whole pack opening fits above it.

## 6. States and motion

- Selected is a gold glow and lift. Disabled is grey stone. Playable is the green glow.
- Focus uses a visible light ring on every control.
- Motion answers an action, marks something as playable, or is quiet ambience (healing-light motes, arena weather).
- `prefers-reduced-motion` stops looping motion and shows match updates at once, without effects.

### Match playback

Server updates are queued by `useMatchPlayback` and shown one at a time. `TableDirector` plays each one: lunge, hit, damage number, landing, death, card draw, turn banner, hero explosion. Input only acts when the newest state is on the table.

### Effects

`src/fx/fxEngine.ts` draws every particle in one instanced call. `src/fx/effects.ts` holds the recipes (impact, summon, pack burst, victory); `SIGNATURES` gives each of the 18 Pokemon types its own shape and colour. A Legendary minion stops the table for 1.5 s with a type seal and its name. Pages without a board use `FxSurface`.

### Evolution and ongoing abilities

While an evolution card is held, every minion it can evolve gets the green ring and a badge with the reduced mana cost. Over such a minion the held card disappears so the badge stays readable. The minion turns white, grows and lands as the next stage. A minion with an ongoing ability carries a gold spark in its keyword strip and pulses each time the ability fires.

## 7. Language

Every visible string goes through `t` in `src/i18n`; the English text is the key and `ko.json` holds the Korean. Card text is converted by `cardText`, server messages by `serverText`, species names by `pokemonName`. The header switch saves the choice and reloads.

## 8. Left out on purpose

Header bar with pills, dashboard stat tiles, subtitles under every heading, parchment dialogs on the board, emoji as icons.
