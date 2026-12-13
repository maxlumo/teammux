  # THE PLANS, as data (rulings 285-6 as amended, 285-13, 285-25 with the parts' additions): '<backend> <length> <shape>
  # <road> <flagged> <part>', a cell's number its line's. The parts are the leader's at the re-pricing; until then one
  # part a backend.
  ends_plan() {
    printf '%s\n' "codex 1500 one product yes 1" "codex 8192 one product yes 1" "codex 8192 one product yes 1" "codex 16384 one product yes 1" "codex 16364 one under yes 1" \
      "omp 1500 many product yes 2" "omp 16384 many product yes 2" "omp 16384 many product yes 2" "omp 16384 one product yes 2" "omp 16364 one under yes 2"
  }
  roads_plan() {
    printf '%s\n' "codex 8192 one paste yes 1" "codex 16384 one paste yes 1" "codex 65536 one paste yes 1" "codex 16384 one keys yes 1" "codex 65536 one keys yes 1" \
      "claude 16384 one paste yes 2" "claude 65536 one paste yes 2" "claude 16384 one keys yes 2" "claude 65536 one keys yes 2" "claude 16384 one product yes 2" "claude 16364 one under yes 2" \
      "omp 16384 one paste yes 3" "omp 65536 one paste yes 3" "omp 16384 one keys yes 3" "omp 65536 one keys yes 3" \
      "dsh 16384 one paste yes 4" "dsh 65536 one paste yes 4" "dsh 16384 one keys yes 4" "dsh 65536 one keys yes 4" "dsh 16384 one product yes 4" "dsh 16364 one under yes 4"
  }
