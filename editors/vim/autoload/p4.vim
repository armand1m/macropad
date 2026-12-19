" Colour swatches for Push-4 configs: every #rrggbb in the buffer is drawn on its own
" colour. Called by syntax/p4.vim when the syntax loads and as the buffer changes.

" The nearest colour in the xterm 6x6x6 cube, for terminals without 'termguicolors'.
function! s:cube(v) abort
  return a:v < 48 ? 0 : a:v < 115 ? 1 : (a:v - 35) / 40
endfunction

let s:colors = {}  " every colour swatched so far, in any buffer

function! s:highlight(hex) abort
  let [l:r, l:g, l:b] = map([0, 2, 4], 'str2nr(a:hex[v:val : v:val + 1], 16)')
  let l:light = (299 * l:r + 587 * l:g + 114 * l:b) / 1000 > 140
  execute printf('highlight p4Swatch_%s guibg=#%s guifg=%s ctermbg=%d ctermfg=%d',
        \ a:hex, a:hex, l:light ? '#000000' : '#ffffff',
        \ 16 + 36 * s:cube(l:r) + 6 * s:cube(l:g) + s:cube(l:b), l:light ? 16 : 231)
endfunction

" reset: the syntax was just (re)loaded, so no swatch rules exist yet.
function! p4#swatches(...) abort
  if a:0 && a:1 || !exists('b:p4_swatches')
    let b:p4_swatches = {}
  endif
  for l:line in getline(1, '$')
    let l:from = 0
    while 1
      let [l:hit, l:start, l:end] = matchstrpos(l:line, '#\x\{6}\%([0-9A-Za-z_]\)\@!', l:from)
      if l:start < 0
        break
      endif
      let l:from = l:end
      let l:hex = tolower(l:hit[1:])
      if !has_key(b:p4_swatches, l:hex)
        let b:p4_swatches[l:hex] = 1
        let s:colors[l:hex] = 1
        call s:highlight(l:hex)
        " Defined after p4Color, so the swatch wins; comments don't contain it.
        execute printf('syntax match p4Swatch_%s /\c#%s\%%([0-9A-Za-z_]\)\@!/', l:hex, l:hex)
      endif
    endwhile
  endfor
endfunction

" A colour scheme change clears highlight groups, which are global: redefine them all.
function! p4#restore() abort
  for l:hex in keys(s:colors)
    call s:highlight(l:hex)
  endfor
endfunction
