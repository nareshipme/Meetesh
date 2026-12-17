# Profile in the notes prompt: with and without

Question: does telling the notes model who "You" is (from Settings > Profile) make the notes better, and can it hurt?

Run it yourself (needs the Gemma 4 E2B file, `MEETESH_TEST_ASSIST_MODEL`):

```
MEETESH_TEST_ASSIST_MODEL=/path/to/gemma-4-E2B-it-Q4_K_M.gguf \
  cargo test -p meetesh-core --features llm --test profile_notes --release -- --nocapture --test-threads=1
```

## What was measured

Four short meetings written by hand (`crates/meetesh-core/tests/profile_notes.rs`), not recorded. Each has one thing
that **You** (the microphone) agree to do. Two are about the person's own work (pricing for small banks, a fintech
partner call), two are not (a team dinner, designer hiring). The profile was Priya Nair, "product lead", "I work on
fintech pricing for small banks". Each meeting was summarised three ways with the real notes prompt:

- **none**: as before.
- **name**: one extra line, "The lines marked You are Priya Nair (also called Priya). Write Priya instead of "you" for what they said or agreed to do."
- **name+work**: the same line plus the role and "about" text, marked as background that must not be mentioned unless the meeting did.

Two numbers per way:

- **named**: the action items name Priya (so "You will send..." becomes "Priya will send...").
- **leak**: an UNRELATED meeting's notes mention one of fintech, pricing, bank, product lead although the meeting never said it. This is the harm to watch for.

## Result (Gemma 4 E2B Q4_K_M, Linux CPU, 4 meetings per way, one run each)

| way | You's action names the person | unrelated meetings with leaked work words |
|---|---|---|
| none | 0 / 4 | 0 / 2 |
| name | **4 / 4** | 0 / 2 |
| name+work | 3 / 4 | 0 / 2 |

Reading the notes (`raw-run.log`): with the **name** line every "You will..." became "Priya will...", and nobody
else's task was given to Priya (Dana kept the invitations). Adding the role and work did not help (3 / 4: in one
meeting the model went back to "You") and adds the risk the leak column checks for, so it is **not** used.

## Decision

The **name-only** line is used in the notes prompt for the on-device model (`Profile::notes_line(false)`), only when
a name is saved in Settings > Profile. It is **not** sent to an online notes provider. Role and "about" are not used
in notes.

## Not measured

- Only four short meetings, one run each, one model. The difference between 0 / 4 and 4 / 4 is large, but this is not
  a statistics claim; a different model or long meetings (several parts merged) may behave differently. Long meetings
  do get the line in every part, but that was not run.
- Hints and Chat: Chat already knows who asks (`Profile::about_line`); live hints were not measured with the profile.
- Names that the transcript spells differently (a nickname the speech engine writes another way), and a person who
  shares a name with someone else in the meeting.
- Real recordings.
