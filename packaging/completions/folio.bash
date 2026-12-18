# Autocompletado de Folio para bash.
# Instalación: folio --completions bash > ~/.local/share/bash-completion/completions/folio
_folio() {
    local cur prev
    cur="${COMP_WORDS[COMP_CWORD]}"
    prev="${COMP_WORDS[COMP_CWORD-1]}"
    case "$prev" in
        --export)
            COMPREPLY=($(compgen -W "html pdf" -- "$cur"))
            return ;;
        --completions)
            COMPREPLY=($(compgen -W "bash zsh fish" -- "$cur"))
            return ;;
        -o|--output)
            COMPREPLY=($(compgen -f -- "$cur"))
            return ;;
    esac
    if [[ "$cur" == -* ]]; then
        COMPREPLY=($(compgen -W "-h --help -V --version -f --foreground -n --new -r --read -e --edit -s --split --export -o --output --completions --" -- "$cur"))
        return
    fi
    compopt -o filenames 2>/dev/null
    COMPREPLY=($(compgen -d -- "$cur") $(compgen -f -X '!*.@(md|markdown|mdown|txt|MD)' -- "$cur"))
}
complete -F _folio folio
