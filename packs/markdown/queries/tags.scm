; drift's own: a Markdown file's outline is its headings. Each says its
; level (the number on the end), because the tree does not: the grammar
; nests sections under `#` headings only, and a heading that is
; underlined starts no section at all.

(atx_heading (atx_h1_marker) (inline) @name) @definition.heading.1
(atx_heading (atx_h2_marker) (inline) @name) @definition.heading.2
(atx_heading (atx_h3_marker) (inline) @name) @definition.heading.3
(atx_heading (atx_h4_marker) (inline) @name) @definition.heading.4
(atx_heading (atx_h5_marker) (inline) @name) @definition.heading.5
(atx_heading (atx_h6_marker) (inline) @name) @definition.heading.6

(setext_heading
  (paragraph (inline) @name)
  (setext_h1_underline)) @definition.heading.1

(setext_heading
  (paragraph (inline) @name)
  (setext_h2_underline)) @definition.heading.2
