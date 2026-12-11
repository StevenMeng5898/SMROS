# hermes_result_line <log>  -> 最后一条结果行，去掉所有 \r；没有则输出空
hermes_result_line() { grep -F 'Hermes test-all result:' "$1" | tail -n 1 | tr -d '\r'; }
# hermes_result_is_pass <line> -> 以 PASS 结尾（允许行尾空白）返回 0
hermes_result_is_pass() {
    _line="$1"
    while :; do
        case "$_line" in
            *" "|*"	") _line="${_line%?}" ;;
            *) break ;;
        esac
    done
    case "$_line" in *"PASS") return 0 ;; *) return 1 ;; esac
}
