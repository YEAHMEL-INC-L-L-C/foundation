# FocusNotice

Mel's creative-focus reminder: a yellow box with dark red text, shown before any AI suggestion in Seeing Sounds. This is a static rendition of `.focus-notice` and `seeingsounds/src/feedback/CreativeFocusNotice.tsx`.

- The words are fixed. The lead is Mel's reminder (`FOCUS_REMINDER`), followed by the promise that Seeing Sounds never writes your lyrics or changes your voice.
- Suggestions stay locked until the checkbox agreeing to the updated Terms and Privacy Policy is ticked. In the app, the tick is saved on the device.
- Text and links use `notice-ink` (#b80010, about 4.9:1 on the yellow). The border and the checkbox tick use logo `red`.
- The box has `role="note"` and is labelled by its title.
- In the app, the title has a pen icon (lucide `PenLine`) that isn't reproduced here.
