" Vim syntax file for Push-4 configs (.p4). Language reference: README.md.
" crates/p4-lang/src/tests.rs checks that every word the parser knows is listed here.

if exists('b:current_syntax')
  finish
endif

syntax case match
syntax iskeyword @,48-57,_

" --- words -------------------------------------------------------------------------
" Blocks and settings
syntax keyword p4Section   device palette combo
syntax keyword p4Setting   tapping_term combo_term brightness color idle press

" The keys of the pad
syntax keyword p4Trigger   k1 k2 k3 k4

" Actions, and the words that shape them
syntax keyword p4Action    tap hold type wait media mouse macro bootloader keydown keyup repeat
syntax keyword p4Action    click move scroll down up
syntax keyword p4Action    midi note cc program velocity channel
" `layer next` / `layer prev` share their words with the media keys of the same name.
syntax keyword p4LayerOp   to toggle while nextgroup=p4LayerRef skipwhite

" LED effects (idle, press) and colour functions
syntax keyword p4Effect    off solid breathe rainbow gradient none flash fade ripple dim

" Named values: built-in colours, mouse buttons, modifiers, keys, media keys
syntax keyword p4Constant  white black left right middle
syntax keyword p4Modifier  cmd command gui win meta super ctrl control alt opt option shift
syntax keyword p4Modifier  rcmd rgui rctrl ralt ropt rshift
syntax keyword p4Key       enter return esc escape backspace tab space minus equal lbracket
syntax keyword p4Key       rbracket backslash semicolon quote grave comma period dot slash
syntax keyword p4Key       capslock printscreen scrolllock pause insert home pageup delete end
syntax keyword p4Key       pagedown
syntax keyword p4Media     play_pause play next prev previous stop eject fast_forward rewind
syntax keyword p4Media     mute volume_up volume_down brightness_up brightness_down

" f1-f24 (a single letter or digit after `+` is matched below, after numbers)
syntax match   p4Key       /\<f\%([1-9]\|1[0-9]\|2[0-4]\)\>/

" `layer`: a definition at the start of a line names a layer, and that name may be
" any word (`layer media ...`), so the head is one match that keywords can't break.
" Elsewhere `layer` is the action: `layer next`, `hold layer while nav`.
syntax match   p4Section   /\<layer\>/
syntax match   p4LayerHead /^\s*layer\s\+\k\+/ contains=p4LayerKw,p4LayerDef
syntax match   p4LayerKw   /\<layer\>/ contained
syntax match   p4LayerDef  /\%(\<layer\s\+\)\@<=\k\+/ contained

" A layer name after to / toggle / while
syntax match   p4LayerRef  /\k\+/ contained

" --- literals ----------------------------------------------------------------------
" Numbers with an optional unit: 200ms 3s 63% -2 0x1f
syntax match   p4Number    /\%(\k\)\@1<!-\=\d\+\%(ms\|s\|%\)\=\k\@!/
syntax match   p4Number    /\<0x\x\+\>/
syntax match   p4Unit      /\d\@1<=\%(ms\|s\|%\)\k\@!/ contained containedin=p4Number

" The key in a shortcut: `cmd+c`, `shift+cmd+4` (after numbers, so `4` here is a key)
syntax match   p4Key       /+\@1<=[a-z0-9]\k\@!/

syntax region  p4String    start=/"/ skip=/\\./ end=/"/ end=/$/ oneline contains=p4Escape
syntax match   p4Escape    /\\[nt"\\]/ contained

" `#` starts a comment, unless it's a #rrggbb colour (exactly six hex digits).
syntax match   p4Color     /#\x\{6}\k\@!/
syntax match   p4Comment   /#\%(\x\{6}\k\@!\)\@!.*$/ contains=p4Todo,@Spell
syntax keyword p4Todo      TODO FIXME XXX NOTE contained

syntax match   p4Operator  /->\||\|+\|,/

" --- colours -----------------------------------------------------------------------
highlight default link p4Section   Statement
highlight default link p4Setting   Keyword
highlight default link p4Trigger   Special
highlight default link p4Action    Keyword
highlight default link p4LayerOp   Keyword
highlight default link p4Effect    Function
highlight default link p4Constant  Constant
highlight default link p4Modifier  Type
highlight default link p4Key       Constant
highlight default link p4Media     Constant
highlight default link p4LayerKw   Statement
highlight default link p4LayerRef  Label
highlight default link p4LayerDef  Label
highlight default link p4Number    Number
highlight default link p4Unit      Number
highlight default link p4String    String
highlight default link p4Escape    SpecialChar
highlight default link p4Color     Constant
highlight default link p4Comment   Comment
highlight default link p4Todo      Todo
highlight default link p4Operator  Operator

let b:current_syntax = 'p4'

" --- colour swatches ----------------------------------------------------------------
" Show each #rrggbb in its own colour, in true-colour (guibg) and 256-colour (ctermbg)
" terminals alike. Set g:p4_color_swatches = 0 to turn this off.
if get(g:, 'p4_color_swatches', 1)
  call p4#swatches(1)
  augroup p4_swatches
    autocmd! * <buffer>
    autocmd TextChanged,TextChangedI <buffer> call p4#swatches()
  augroup END
  augroup p4_swatches_restore
    autocmd!
    autocmd ColorScheme * call p4#restore()
  augroup END
endif
