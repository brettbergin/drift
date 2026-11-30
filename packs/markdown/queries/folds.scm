; What folds in Markdown that indentation does not say: a section, under
; its heading. Only a section that starts with a heading: the text
; before a file's first heading is a section too, and is not something
; to put away under its first line.

(section . (atx_heading)) @fold
(section . (setext_heading)) @fold
