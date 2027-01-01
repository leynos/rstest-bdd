step-error-missing-fixture = Falta a fixture '{ $name }' do tipo '{ $ty }' para a função de passo '{ $step }'
step-error-execution = Erro ao executar o passo '{ $pattern }' através da função '{ $function }': { $message }
step-error-panic = Pânico no passo '{ $pattern }', função '{ $function }': { $message }
step-error-docstring-decode = Falha na descodificação do docstring do passo '{ $pattern }' pela função '{ $function }' com descodificador '{ $decoder }': { $message }
step-keyword-parse-error = palavra-chave de passo inválida: { $keyword }
unsupported-step-type = tipo de passo não suportado: { $step_type }
placeholder-pattern-mismatch = o padrão não corresponde
placeholder-invalid-placeholder = sintaxe de marcador inválida: { $details }
placeholder-invalid-pattern = padrão de passo inválido: { $pattern }
placeholder-syntax = sintaxe de marcador inválida: { $details }
placeholder-syntax-detail = { $reason } no byte { $position } (índice zero){ $suffix }
placeholder-syntax-suffix = para o marcador '{ $placeholder }'
step-context-ambiguous-override = Substituição de fixture ambígua: mais do que uma fixture corresponde a type_id { $type_id }. Substituição ignorada.
panic-message-opaque-payload = <carga opaca de pânico do tipo { $type }>
assert-step-ok-panic = o passo devolveu um erro: { $error }
assert-step-err-success = o passo teve sucesso de forma inesperada
assert-step-err-missing-substring = o erro '{ $display }' não contém '{ $expected }'

assert-skip-not-skipped = esperava-se que { $target } registasse um resultado ignorado
assert-skip-missing-message = esperava-se que { $target } fornecesse uma mensagem de salto que contivesse '{ $expected }'
assert-skip-missing-substring = a mensagem de salto '{ $actual }' não contém '{ $expected }'
assert-skip-unexpected-message = esperava-se que { $target } não fornecesse uma mensagem de salto
assert-skip-flag-mismatch = esperava-se que o sinalizador '{ $flag }' de { $target } fosse { $expected }, mas era { $actual }

execution-error-skip = Passo ignorado{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Passo não encontrado no índice { $index }: { $keyword } { $text } (feature: { $feature_path }, cenário: { $scenario_name })
execution-error-missing-fixtures = O passo '{ $step_pattern }' (definido em { $step_location }) requer fixtures { $required }, mas os seguintes estão em falta: { $missing }. Detalhes dos fixtures solicitados: { $missing_requirements }. Fixtures disponíveis do cenário: { $available } { $has_suggestion ->
    [yes] Selecione um cenário suportado por harness para que rstest_bdd_harness_context seja inserido.
   *[no] {""}
} (feature: { $feature_path }, cenário: { $scenario_name })
execution-error-handler-failed = Passo falhou no índice { $index }: { $keyword } { $text } - { $error } (feature: { $feature_path }, cenário: { $scenario_name })

failure-context-at = em { $location }
failure-context-docstring-at = em { $location } (docstring)

failure-context-rule = regra: { $rule }
failure-context-scenario = cenário: { $scenario }
failure-context-example = exemplo: { $example }
failure-context-step = passo: { $keyword } { $step }
failure-context-docstring-relative = nota: linha e coluna do descodificador, quando indicadas, são relativas ao corpo normalizado e substituído do docstring
