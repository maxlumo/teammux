  # THE PLANS, as data (rulings 285-6 as amended, 285-13, 285-25 with the parts' additions): '<backend> <length> <shape>
  # <road> <flagged> <part>', a cell's number its line's. The parts are the leader's (ruling 285-31, the re-pricing): at most
  # three cells a part, in the plan's order: ends_plan 5 parts, roads_plan 10. Lines are APPENDED, so a cell keeps its
  # number: roads parts 9 (the codex ladder by the tool's keys) and 10 (omp's many lines by the tool's paste), ruling 285-40;
  # ends part 5 (codex's short line and 65,536 by the product, its deliveries pasted), ruling 285-43.
  ends_plan() {
    printf '%s\n' "codex 1500 one product yes 1" "codex 8192 one product yes 1" "codex 8192 one product yes 1" "codex 16384 one product yes 2" "codex 16364 one under yes 2" \
      "omp 1500 many product yes 3" "omp 16384 many product yes 3" "omp 16384 many product yes 3" "omp 16384 one product yes 4" "omp 16364 one under yes 4" \
      "codex 40 one product yes 5" "codex 65536 one product yes 5"
  }
  roads_plan() {
    printf '%s\n' "codex 8192 one paste yes 1" "codex 16384 one paste yes 1" "codex 65536 one paste yes 1" "codex 16384 one keys yes 2" "codex 65536 one keys yes 2" \
      "claude 16384 one paste yes 3" "claude 65536 one paste yes 3" "claude 16384 one keys yes 3" "claude 65536 one keys yes 4" "claude 16384 one product yes 4" "claude 16364 one under yes 4" \
      "omp 16384 one paste yes 5" "omp 65536 one paste yes 5" "omp 16384 one keys yes 6" "omp 65536 one keys yes 6" \
      "dsh 16384 one paste yes 7" "dsh 65536 one paste yes 7" "dsh 16384 one keys yes 7" "dsh 65536 one keys yes 8" "dsh 16384 one product yes 8" "dsh 16364 one under yes 8" \
      "codex 2640 one keys yes 9" "codex 4650 one keys yes 9" "codex 8192 one keys yes 9" "omp 16384 many paste yes 10"
  }
