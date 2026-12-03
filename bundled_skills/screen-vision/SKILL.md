---
name: screen-vision
description: Capture and inspect the user's screen on demand after explicit Windows popup permission.
---

# Screen Vision Skill

When the user asks what is on their screen, to read an error, or to look at what they're viewing:
1. Call `see_screen` with a clear `question` describing what to look for.
2. Windows will automatically show a Yes/No permission pop-up to the user before capturing.
3. If the user declines, respect their decision and do not retry unless asked again.
