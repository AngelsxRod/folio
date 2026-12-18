# Autocompletado de Folio para fish.
# Instalación: folio --completions fish > ~/.config/fish/completions/folio.fish
complete -c folio -s h -l help -d 'Muestra la ayuda'
complete -c folio -s V -l version -d 'Muestra la versión'
complete -c folio -s f -l foreground -d 'Se queda en la terminal'
complete -c folio -s n -l new -d 'Abre un documento vacío'
complete -c folio -s r -l read -d 'Abre en modo lectura'
complete -c folio -s e -l edit -d 'Abre en modo edición'
complete -c folio -s s -l split -d 'Abre en vista dividida'
complete -c folio -l export -x -a 'html pdf' -d 'Exporta sin abrir ventana'
complete -c folio -s o -l output -r -F -d 'Archivo de salida de --export'
complete -c folio -l completions -x -a 'bash zsh fish' -d 'Imprime el autocompletado'
complete -c folio -k -a '(__fish_complete_suffix .md .markdown .mdown .txt)'
