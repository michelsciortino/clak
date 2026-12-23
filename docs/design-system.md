# Clak's design system (audit and proposal)

**Status: draft for discussion.** The audit reads `main` at `e80d47a` (0.4). The desktop's
pages are unchanged.

## In short

Clak has a recognizable look and the start of a design system, in `ui/clak.css`: colors and
motion are defined once and used everywhere. Sizes, spacing and the web page of
`clak-daemon` are not, and nothing is written down. That is enough for two desktop systems
drawn from the same CSS; it isn't for Android and iOS.

| Part | State | Evidence |
| --- | --- | --- |
| Colors | Good | Light and dark, by role; few colors outside `clak.css`, mostly in Mac details |
| Motion | Good | Every transition uses `--fast`, `--normal` and `--ease`; reduced motion is respected |
| Buttons, fields, badges, cards | Good | One definition, with Windows and Mac variants |
| The wire (solid, dashed, red) | Good | Clak's own sign, explained in `clak.css` |
| Corner radius | Partial | 20 uses of a variable, 42 plain values |
| Text size | Missing | 88 plain values, 15 different ones, down to 9 px |
| Spacing | Missing | No variable; 81 different `padding` values, 31 `gap` values |
| `clak-daemon --web` | Apart | Its own palette and names: `--muted` for `--quiet`, `--deny` for `--danger`, another dark accent |
| Windows contrast themes | Missing | No `forced-colors` rule |
| Touch | Missing | Buttons are 32 px high, 28 px on the Mac; Android asks for 48 dp, iOS for 44 pt |

Counts are of the declarations in `ui/*.css`.

## The rule

**The same Clak, at home on each system.** What Clak means is the same everywhere; what the
system owns stays the system's.

| The same everywhere | The system's own |
| --- | --- |
| Color roles and what they mean | Font, and the reader's text size |
| The wire: solid is a permission, dashed a question, red a block | Controls, navigation, back gesture |
| The order of a question: who, what, on which program, for how long | Window material, notifications |
| The words: Allow once, Deny, Block | Size of what is touched or clicked |
| The mark and the state labels | The user's accent, where the system offers one |

A question must read the same on every system: it is where the user decides, so a difference
there is a safety problem and not a matter of taste.

## Tokens

### Colors: one source

`ui/clak.css` stays the only place where a color is written. `scripts/android-colors.mjs`
makes Android's `colors.xml` from it, and CI fails when they differ. iOS can have the same
script with another output.

| Role | Meaning |
| --- | --- |
| `accent`, `accent-text` | The main action, what is in use |
| `text`, `quiet`, `faint` | Text, from the most to the least important |
| `solid`, `card`, `stroke`, `subtle` | Surfaces and their edges |
| `ok` | Allowed, connected |
| `caution` | A question, something to look at |
| `danger` | A block, a refusal, a destructive command |

State is never told by color alone: a word or the line's style goes with it.

### Sizes: to be added

Proposed from the values that are already the most used. Desktop in px, phones in dp or pt.

| Token | Desktop | Phone |
| --- | --- | --- |
| `space-1` … `space-6` | 4, 8, 12, 16, 20, 24 | the same |
| `radius-small`, `radius`, `radius-card` | 4, 6, 10 | the same |
| `text-small` | 12 | 14, scaled by the user's setting |
| `text-body` | 14, Mac 13 | 16, scaled |
| `text-title` | 20, Mac 19 | 28, scaled |
| `target` | 32, Mac 28 | 48 on Android, 44 on iOS |

## Steps

1. Agree on the rule and the names above.
2. Give `clak-daemon --web` the palette of `clak.css`. It is the page read on a phone today, so
   it is the first place where the two looks meet.
3. Add the size tokens, and move the pages to them one style sheet at a time, with the
   README's screenshots to compare.
4. Add `forced-colors` rules for Windows.
5. Draw the question for Android and iOS from the same parts, before the rest of the app.

Android's prototype already follows the colors, the radius and the 48 dp target.
