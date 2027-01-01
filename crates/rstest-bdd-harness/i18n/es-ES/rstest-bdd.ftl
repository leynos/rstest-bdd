step-error-missing-fixture = Falta la fixture «{ $name }» de tipo «{ $ty }» para la función de paso «{ $step }»
step-error-execution = Error al ejecutar el paso «{ $pattern }» mediante la función «{ $function }»: { $message }
step-error-panic = Pánico en el paso «{ $pattern }», función «{ $function }»: { $message }
step-error-docstring-decode = Falló la decodificación del docstring del paso «{ $pattern }» mediante la función «{ $function }» con decodificador «{ $decoder }»: { $message }
step-keyword-parse-error = palabra clave de paso inválida: { $keyword }
unsupported-step-type = tipo de paso no compatible: { $step_type }
placeholder-pattern-mismatch = el patrón no coincide
placeholder-invalid-placeholder = sintaxis de marcador inválida: { $details }
placeholder-invalid-pattern = patrón de paso inválido: { $pattern }
placeholder-syntax = sintaxis de marcador inválida: { $details }
placeholder-syntax-detail = { $reason } en el byte { $position } (comenzando en cero){ $suffix }
placeholder-syntax-suffix = para el marcador «{ $placeholder }»
step-context-ambiguous-override = Sobrescritura de fixture ambigua: más de una fixture coincide con type_id { $type_id }. Se ignoró la sobrescritura.
panic-message-opaque-payload = <carga opaca de pánico de tipo { $type }>
assert-step-ok-panic = el paso devolvió un error: { $error }
assert-step-err-success = el paso tuvo éxito de forma inesperada
assert-step-err-missing-substring = el error «{ $display }» no contiene «{ $expected }»

assert-skip-not-skipped = se esperaba que { $target } registrara un resultado omitido
assert-skip-missing-message = se esperaba que { $target } proporcionara un mensaje de omisión que contuviera '{ $expected }'
assert-skip-missing-substring = el mensaje de omisión '{ $actual }' no contiene '{ $expected }'
assert-skip-unexpected-message = se esperaba que { $target } no proporcionara un mensaje de omisión
assert-skip-flag-mismatch = se esperaba que la bandera '{ $flag }' de { $target } fuera { $expected }, pero era { $actual }

execution-error-skip = Paso omitido{ $has_message ->
    *[no] {""}
    [yes] : { $message }
}
execution-error-step-not-found = Paso no encontrado en el índice { $index }: { $keyword } { $text } (feature: { $feature_path }, escenario: { $scenario_name })
execution-error-missing-fixtures = El paso «{ $step_pattern }» (definido en { $step_location }) requiere fixtures { $required }, pero faltan los siguientes: { $missing }. Detalles de los fixtures solicitados: { $missing_requirements }. Fixtures disponibles del escenario: { $available } { $has_suggestion ->
    [yes] Seleccione un escenario respaldado por harness para que se inserte rstest_bdd_harness_context.
   *[no] {""}
} (feature: { $feature_path }, escenario: { $scenario_name })
execution-error-handler-failed = Paso falló en el índice { $index }: { $keyword } { $text } - { $error } (feature: { $feature_path }, escenario: { $scenario_name })

failure-context-at = en { $location }
failure-context-docstring-at = en { $location } (docstring)

failure-context-rule = regla: { $rule }
failure-context-scenario = escenario: { $scenario }
failure-context-example = ejemplo: { $example }
failure-context-step = paso: { $keyword } { $step }
failure-context-docstring-relative = nota: la línea y la columna del decodificador, cuando se informan, son relativas al cuerpo normalizado y sustituido del docstring
