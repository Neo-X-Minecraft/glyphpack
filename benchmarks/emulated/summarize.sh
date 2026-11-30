#!/usr/bin/env bash
# Merge Callgrind event totals, checking the event layout and both exact repeats.
set -euo pipefail
build=${1:-generated/emulated}
dest=${2:-benchmarks/results/emulated}
mkdir -p "$dest"
csv="$build/cache-results.tmp"
printf '%s\n' 'run,cache,packing,pattern,input_bytes,effort,integrity,mask,output,warmups,revision,packet_sha256,Ir,Dr,Dw,I1mr,D1mr,D1mw,ILmr,DLmr,DLmw,Bc,Bcm,Bi,Bim' > "$csv"
counts() {
    awk '
      /^events:/ { valid=($0=="events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw Bc Bcm Bi Bim") }
      /^totals:/ { if (!valid || $2<=0 || NF>14) exit 1
                   for(i=2;i<=14;i++) printf "%s%.0f", (i==2?"":","), $i+0
                   print ""; n++ }
      END { if (n!=1) exit 1 }
    ' "$1"
}
while read -r codec pattern bytes effort integrity mask output warm; do
    [[ -z $codec || $codec == \#* ]] && continue
    key="$codec-$pattern-$bytes-$effort-$integrity-$mask-$output-$warm"
    for run in first repeat capacity control contended; do
        cache=primary
        if [[ $run == capacity ]]; then cache=smaller; fi
        dir="$build/runs/$run/$cache/$key"
        if [[ $run == control || $run == contended ]]; then
            if ! grep -Fxq "$codec $pattern $bytes $effort $integrity $mask $output $warm" "$build/controls.txt"; then continue; fi
        fi
        hash=$(<"$dir/packet.sha256")
        [[ $hash == "$(<"$build/runs/first/primary/$key/packet.sha256")" ]]
        for rev in base head; do
            value=$(counts "$dir/$rev.cg")
            ref=""
            if [[ $run == repeat ]]; then ref=first; elif [[ $run == contended ]]; then ref=control; fi
            if [[ -n $ref && $value != "$(counts "$build/runs/$ref/$cache/$key/$rev.cg")" ]]; then
                echo "Counter repeat differs: $run/$key/$rev" >&2
                exit 1
            fi
            if [[ $run == capacity ]]; then
                # Changing the cache geometry may only change cache misses.
                fixed_fields=1-3,10-13
                reference=$(counts "$build/runs/first/primary/$key/$rev.cg")
                [[ $(cut -d, -f"$fixed_fields" <<< "$value") == "$(cut -d, -f"$fixed_fields" <<< "$reference")" ]]
            fi
            printf '%s\n' "$run,$cache,$codec,$pattern,$bytes,$effort,$integrity,$mask,$output,$warm,$rev,$hash,$value" >> "$csv"
        done
    done
done < benchmarks/emulated/cases.txt
cp "$csv" "$dest/cache-events.csv"
# Pair the primary and smaller-cache results for each workload.
awk -F, '
    BEGIN { OFS=","; print "packing,pattern,input_bytes,effort,integrity,mask,output,warmups,release_instructions,candidate_instructions,instruction_change_pct,release_l1d_misses,candidate_l1d_misses,release_ll_misses,candidate_ll_misses,release_small_ll_misses,candidate_small_ll_misses,release_branch_misses,candidate_branch_misses" }
    $1=="first" || $1=="capacity" {
        key=$3; for (i=4; i<=10; i++) key=key OFS $i
        ll=$19+$20+$21
        if ($1=="first") {
            ins[$11]=$13; l1d[$11]=$17+$18; last[$11]=ll; mis[$11]=$23+$25
        } else if ($11=="base") {
            small=ll
        } else {
            print key,ins["base"],ins["head"],sprintf("%.2f",100*(ins["head"]/ins["base"]-1)),l1d["base"],l1d["head"],last["base"],last["head"],small,ll,mis["base"],mis["head"]
        }
    }
' "$csv" > "$dest/cache-summary.csv"
