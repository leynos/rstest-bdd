step-error-missing-fixture = Fixtura „{ $name }” de tip „{ $ty }” lipsește pentru funcția de pas „{ $step }”
step-error-execution = Eroare la executarea pasului „{ $pattern }” prin funcția „{ $function }”: { $message }
step-error-panic = Panicǎ în pasul „{ $pattern }”, funcția „{ $function }”: { $message }
step-error-docstring-decode = Decodificarea docstring-ului a eșuat pentru pasul „{ $pattern }” prin funcția „{ $function }” cu decodorul „{ $decoder }”: { $message }
step-keyword-parse-error = cuvânt cheie de pas invalid: { $keyword }
unsupported-step-type = tip de pas neacceptat: { $step_type }
placeholder-pattern-mismatch = șablonul nu se potrivește
placeholder-invalid-placeholder = sintaxă invalidă pentru loc rezervat: { $details }
placeholder-invalid-pattern = șablon de pas invalid: { $pattern }
placeholder-syntax = sintaxă invalidă pentru loc rezervat: { $details }
placeholder-syntax-detail = { $reason } la octetul { $position } (indexare de la zero){ $suffix }
placeholder-syntax-suffix = pentru locul rezervat „{ $placeholder }”
step-context-ambiguous-override = Înlocuire de fixtură ambiguă: mai multe fixturi corespund type_id { $type_id }. Înlocuirea a fost ignorată.
panic-message-opaque-payload = <încărcătură de panică opacă de tip { $type }>
assert-step-ok-panic = pasul a returnat o eroare: { $error }
assert-step-err-success = pasul a reușit neașteptat
assert-step-err-missing-substring = eroarea „{ $display }” nu conține „{ $expected }”

assert-skip-not-skipped = s-a așteptat ca { $target } să înregistreze un rezultat skip
assert-skip-missing-message = s-a așteptat ca { $target } să furnizeze un mesaj de skip care să conțină '{ $expected }'
assert-skip-missing-substring = mesajul de skip '{ $actual }' nu conține '{ $expected }'
assert-skip-unexpected-message = s-a așteptat ca { $target } să nu furnizeze un mesaj de skip
assert-skip-flag-mismatch = s-a așteptat ca flag-ul '{ $flag }' al { $target } să fie { $expected }, dar a fost { $actual }

execution-error-skip = Pas omis{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Pas negăsit la indexul { $index }: { $keyword } { $text } (feature: { $feature_path }, scenariu: { $scenario_name })
execution-error-missing-fixtures = Pasul „{ $step_pattern }” (definit la { $step_location }) necesită fixturi { $required }, dar următoarele lipsesc: { $missing }. Detalii despre fixturi solicitate: { $missing_requirements }. Fixturi disponibile din scenariu: { $available } { $has_suggestion ->
    [yes] Selectați un scenariu susținut de harness pentru ca rstest_bdd_harness_context să fie inserat.
   *[no] {""}
} (feature: { $feature_path }, scenariu: { $scenario_name })
execution-error-handler-failed = Pas eșuat la indexul { $index }: { $keyword } { $text } - { $error } (feature: { $feature_path }, scenariu: { $scenario_name })

failure-context-at = la { $location }
failure-context-docstring-at = la { $location } (docstring)

failure-context-rule = regulă: { $rule }
failure-context-scenario = scenariu: { $scenario }
failure-context-example = exemplu: { $example }
failure-context-step = pas: { $keyword } { $step }
failure-context-docstring-relative = notă: linia și coloana decodorului, când sunt raportate, se referă la corpul normalizat și substituit al docstring-ului
