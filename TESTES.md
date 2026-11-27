# Checklist de validação em Windows 10/11 x64

Faça primeiro com um executável de teste conhecido, sem jogo competitivo, sem conta de administrador e sem trabalhos abertos. Não desabilite proteções. Registre a versão do Windows, driver de GPU e eventuais mensagens.

1. Abra o EXE portátil. Confirme as quatro métricas ou a indicação de indisponibilidade. Troque de página e volte usando só teclado. Confira que a segunda instância não pode gravar ajustes.
2. Use o atalho de travada e o botão com alguns segundos de diferença. Abra os JSONs na pasta de dados; confirme que têm amostras cronológicas, valores ausentes como `null` e no máximo 65 amostras.
3. Use **Listar planos**. Se houver dois planos disponíveis e puder alternar, anote o plano ativo, selecione o outro no app, inicie um executável que possa fechar e confirme com `powercfg /getactivescheme` antes, durante e depois. Verifique também o fluxo **Encerrar apenas o modo de jogo**.
4. Com o jogo de teste em sessão, feche o app à força, reabra e restaure pela área de recuperação. Repita, escolhendo outro plano por fora antes de reabrir: o plano externo deve ser preservado.
5. Importe duas capturas reais do mesmo jogo e compare com os números do PresentMon. Tente importar duas com jogos diferentes: o app não deve calcular variação percentual entre elas.
6. Em um jogo Unreal de teste compatível e fechado, copie um INI antes. Gere a prévia, grave e desfaça; o conteúdo deve voltar exatamente. Edite o INI por fora depois de gravar e veja que **Desfazer** sinaliza conflito.
7. Rode os inventários sem elevação, verifique os atalhos nativos e compare tamanho lógico de uma pequena pasta de teste sem links. Nenhum arquivo deve ser apagado.

Os testes automatizados não mudam planos do Windows, não tocam em perfis de jogos reais e não instalam nada.
