# Quadro Leve

Utilitário em Rust para investigar travadas e fazer ajustes reversíveis em jogos no Windows. O app roda localmente, não usa conta e não envia dados. Não é necessário instalador nem execução como administrador.

## Comece por aqui

1. No Windows x64, extraia o pacote e abra `Quadro-Leve.exe`. O executável do pacote não é assinado.
2. Na **Visão geral**, acompanhe CPU, RAM, disco e, quando o contador estiver disponível, o motor de GPU 3D mais ativo. Ao sofrer uma travada, use **Ctrl + Alt + F9** ou o botão. A captura salva até 65 amostras de aproximadamente um segundo em JSON. O atalho só funciona com o app aberto.
3. Em **Perfis de jogo**, informe o caminho completo do executável do jogo (não do launcher). Escolha um plano de energia existente, revise o que está rodando e inicie a sessão. Se o app for fechado normalmente ou o jogo terminar, o plano anterior é restaurado. Se o app travar ou o PC reiniciar, reabra o Quadro Leve, entre em **Perfis de jogo** e clique em **Restaurar plano anterior**. Se você mudou para outro plano por fora, o app não o substitui.
4. Para medir FPS, grave dois CSVs com [Intel PresentMon](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md). Use o mesmo jogo, cena, resolução, limite de FPS e intervalo de captura. Importe os dos botões **Antes** e **Depois**. O app mostra FPS médio (quadros ÷ tempo), 1% low (inverso da média do pior 1%), P99 em ms, e a quantidade de intervalos ≥50 ms. Use a mesma coluna de medição nos dois CSVs; FPS de apresentação não equivale necessariamente a quadros que chegaram ao monitor.
   Para ver o painel sem capturar um jogo, use o par claramente identificado como sintético na pasta `exemplos`.
5. Em **Gráficos do jogo**, selecione um `GameUserSettings.ini` Unreal compatível, no seu `%LOCALAPPDATA%\…\Saved\Config\…`. Feche o jogo primeiro. O app mostra as chaves que pretende mudar, guarda o original e só grava após confirmação. A opção **Desfazer** não sobrescreve um arquivo que o jogo tenha mudado depois. Se houver conflito, o JSON na pasta de dados conserva o original no campo `before`; recupere manualmente com o jogo fechado. Arquivar mantém o backup para recuperação manual. Configs UTF-16, seções não padrão ou jogos que sobrescrevem essas chaves não são suportados.
6. **Windows** lista inicialização, tarefas, serviços e processos; os atalhos abrem as telas nativas. **Armazenamento** contabiliza arquivos locais, pula links de junção/reparse e não exclui nada. **Histórico** inclui ações locais recentes.

## Escopo desta versão

- Alvo: Windows 10/11 x64, com driver gráfico compatível com o renderizador OpenGL. Se o Windows ou o driver não disponibilizar um contador, a interface mostra “—”, não zero. O medidor de GPU não soma todas as GPUs nem mede VRAM. O inventário de processos mostra CPU, memória privada e E/S sob demanda. Não há atribuição de travadas ao jogo em tempo real nem garantia de ganho de FPS.
- FPS **por importação**: depende de CSV externo, não vem com PresentMon. Capturas com múltiplos fluxos de tamanho próximo são rejeitadas. Em cada captura use o mesmo processo e uma única cadeia de apresentação; gráficos são blocos de amostras, não uma sincronização entre partidas.
- A preferência de GPU é ajustada na tela do próprio Windows. Inicialização, tarefas e serviços têm inventário e atalhos, não comandos para desativar. A lista por jogo é manual; não fecha nem pausa apps, não tenta detectar downloads/gravações. Não desativa Defender, firewall, Windows Update ou outros mecanismos de proteção. Não edita o Registro e não injeta código.
- Planos de energia são uma configuração do sistema, não só do jogo. Restrições do fabricante, do administrador ou do Windows podem impedir a troca. O app acompanha apenas o executável iniciado: se o launcher passar o jogo para outro processo e fechar, restaura o plano antes.
- Os dados ficam em `%LOCALAPPDATA%\QuadroLeve`; capturas e backups podem conter PID, caminho ou nome de apps. Confira antes de compartilhar. A interface usa limite de 200 registros no histórico e não apaga capturas.
- A release inicial foi compilada para Windows x64, e a lógica portátil foi testada. Pendentes: execução real da interface em Windows, medições em jogos e validação de contadores por driver. Veja [TESTES.md](TESTES.md).

## Compilar e publicar

Com Rust estável instalado em um Windows x64:

```powershell
cargo fmt --all --check
cargo test --locked
cargo build --release --locked
```

O binário sai em `target\release\quadro-leve.exe`. A ação Windows valida formatação, testes e compilação em PRs e pushes, mas não publica releases automaticamente. Para publicar, envie a **pasta de código-fonte** ao repositório (incluindo `.github`, `Cargo.lock`, `assets`, licenças e sem `target`). Para distribuir um build sem validação no seu PC, use **pre-release** e anexe o ZIP Windows à release. Licença MIT; veja os avisos das dependências em [THIRD-PARTY.html](THIRD-PARTY.html).

### Referências técnicas

- [Opções de linha de comando do Powercfg](https://learn.microsoft.com/en-us/windows-hardware/design/device-experiences/powercfg-command-line-options)
- [API de contadores Windows PDH](https://learn.microsoft.com/en-us/windows/win32/api/pdh/)
- [Atalhos globais Win32](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey)
- [Páginas de Configurações do Windows](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings)
