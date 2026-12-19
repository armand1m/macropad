" Indentation for Push-4 configs: one level inside each { } or ( ) left open.
if exists('b:did_indent')
  finish
endif
let b:did_indent = 1

setlocal indentexpr=P4Indent() indentkeys=0},0),!^F,o,O
setlocal autoindent nosmartindent nocindent
let b:undo_indent = 'setlocal indentexpr< indentkeys< autoindent< smartindent< cindent<'

if exists('*P4Indent')
  finish
endif

function! P4Indent() abort
  let l:prev = prevnonblank(v:lnum - 1)
  if l:prev == 0
    return 0
  endif
  " Drop a trailing comment (a `#` that isn't a #rrggbb colour) before looking at the end.
  let l:code = substitute(getline(l:prev), '#\%(\x\{6}\%([0-9A-Za-z_]\)\@!\)\@!.*$', '', '')
  let l:ind = indent(l:prev)
  if l:code =~# '[{(]\s*$'
    let l:ind += shiftwidth()
  endif
  if getline(v:lnum) =~# '^\s*[})]'
    let l:ind -= shiftwidth()
  endif
  return l:ind
endfunction
