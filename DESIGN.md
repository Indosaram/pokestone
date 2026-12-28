# Pokestone design

Pokestone is a card game on a lounge table in a Pokémon Center. Every screen is a place in that lounge, drawn at full viewport, never a web page with panels.

## 1. Places

| Screen | Place | Primary action |
|---|---|---|
| Register (4 steps) | Pokémon Center lounge: Welcome → Trainer Select → Nickname → Secret Key | One decision per step |
| Login | The same lounge, returning-trainer key plaque | Unlock |
| Play (`hall`) | Mode rail on top, deck tray on the left, launch panel on the right; Tower and Arena take the full width because they bring their own deck | Round Play button |
| Quests (`quests`) | Adventure Log book with Daily, Weekly, Journey & Achievements tabs | Claim / Claim All |
| Shop | Packs standing on the counter | Open or buy a pack |
| Pack opening | Pack and pedestal, then five cards on the table | Flip, tap a card to read it up close, then claim |
| Collection (`decks`) | An open book with class bookmarks, deck list on the right | Save deck |
| Match | Board painted for the chosen arena | End turn |
| Mulligan, Discover, Choose One, result | Straight over the dimmed board, no paper dialog | One stone button |

## 2. Materials

One bright thing per screen: the gold button or the round Play button. Everything around it stays flat, dark and unlit.

Materials are defined once in `apps/web/src/theme.css` and drawn with the painted pieces in `apps/web/public/ui`. Nothing else is used as a surface.

- **Pokémon Center Lounge** (`.pk-hall`): hand-painted Pokémon Center lounge background (`/scenes/hall.webp`) with crimson arches, glowing healing alcoves, and soft edge vignette so foreground controls hold strong contrast.
- **Panel** (`.pk-panel`): flat dark surface with a hairline edge. Holds controls and lists in the lounge, shop and rankings. `.pk-note` is the slightly lighter area inside it.
- **Wood** (`.pk-wood`): dark walnut with a forged metal rim. Collection, match and pack opening only.
- **Paper** (`.pk-paper`): only for things that are paper: card text and book pages.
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

- `.pk-btn`: carved gold button. One per screen. `.pk-btn--stone` is the secondary action; in the lounge it is a hairline outline.
- `.pk-play`: large round Play medallion.
- `.pk-heading`: plain screen title. `.pk-ribbon` is kept for the match and pack opening.
- `.pk-bar`: bottom bar with navigation, gold and trainer.
- `.pk-stepper`: four-step onboarding progress rail inside `.pk-socket`; completed steps allow jumping back.
- `.pk-guide`: compact non-blocking in-game starter guide strip above `.pk-stage` guiding new trainers through Welcome Packs → Auto-Build Deck → First Practice Match, hidden once completed or skipped.
- `.pk-mode-rail`: the seven match modes in one row; four over three on a phone.
- `.pk-roster`: nine trainers, five over four, tall enough to keep every face whole.
- `.pk-climb`: the Battle Tower floors, stacked as a tower on wide screens.
- `CardRowList`: read-only deck list in plain text: cost, name, copies; `detailed` adds stats and rules text where the player picks between cards.
- `CardView`, `MinionToken`, `HeroMedallion`: game pieces, the same art and frame everywhere. Golden cards use forged 24K gold frames (`minion-golden.webp`, `spell-golden.webp`), dual-layer holographic/prismatic foil sheen, animated spell energy aura, and a gold star crest, settling into a static specular luster under `prefers-reduced-motion`.

Layout: full-viewport cover (`.pk-hall`, `100dvh`, fixed header + scrolling `.pk-stage` body + fixed footer); the bottom bar is fixed in flow; only lists inside a place scroll. Each onboarding step centers a single bounded focal group inside `.pk-stage`. On a phone the main action of a screen comes before supporting lists, a room or queue wait moves to the top, and controls are at least 40px tall. On a phone held sideways the bar shrinks and a whole pack opening fits above it.

## 6. States and motion

- A selected tile has a gold outline, a selected tab a pale fill; neither glows. Disabled is grey stone. Playable is the green glow.
- Focus uses a visible light ring on every control.
- Motion answers an action, marks something as playable, or is quiet ambience (healing-light motes, arena weather).
- `prefers-reduced-motion` stops looping motion and shows match updates at once, without effects.

### Match playback

Server updates are queued by `useMatchPlayback` and shown one at a time. `TableDirector` plays each one: lunge, hit, damage number, landing, death, card draw, turn banner, hero explosion. Input only acts when the newest state is on the table.

### Effects

`src/fx/fxEngine.ts` draws every particle in one instanced call. `src/fx/effects.ts` holds the recipes (impact, summon, pack burst, victory); `SIGNATURES` gives each of the 18 Pokemon types its own shape and colour. A Legendary minion stops the table for 1.5 s with a type seal and its name. Pages without a board use `FxSurface`.

### Evolution and ongoing abilities

While an evolution card is held, every minion it can evolve gets the green ring and a badge with the reduced mana cost. Over such a minion the held card disappears so the badge stays readable. The minion turns white, grows and lands as the next stage. A minion with an ongoing ability carries a gold spark in its keyword strip and pulses each time the ability fires.

### Spell Damage

A minion with Spell Damage carries a sapphire-violet arcane aura, orbiting star motes, and a `+{N}` arcane star emblem in its keyword strip (removed immediately if silenced). Damaging spells and secrets in hand show boosted numbers in `*N*` sapphire emphasis with a subtle arcane art shimmer. Casting an empowered spell or triggering a damaging secret channels arcane links from each Spell Damage minion into the caster, intensifies the cast rune and projectile trail, and layers an arcane star burst and crystal harmonic chime onto the hit. Under `prefers-reduced-motion`, looping auras settle into a static arcane sheen.

## 7. Language

Every visible string goes through `t` in `src/i18n`; the English text is the key and `ko.json` holds the Korean. Card text is converted by `cardText`, server messages by `serverText`, species names by `pokemonName`. The header switch saves the choice and reloads.

## 8. Left out on purpose

Header bar with pills, dashboard stat tiles, subtitles under every heading, parchment dialogs on the board, emoji as icons.
