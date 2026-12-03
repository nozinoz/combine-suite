@echo off
rem HV-086 low-spec check on the Yoga: Harvesta test build, its own data folder (C:\HvTest\data),
rem the built-in demo beats only (no music). About 15 minutes; Harvesta opens and closes twice.
title Harvesta low-spec check - about 15 minutes - please leave it running
cd /d C:\HvTest
set HARVESTA_DATA_DIR=C:\HvTest\data
echo.
echo  Harvesta low-spec check: about 15 minutes. Please leave it running.
echo  Demo beats will play; you can mute the laptop, it does not change the test.
echo  Harvesta opens and closes twice by itself. This window closes when it is done.
echo.
echo %date% %time% start > C:\HvTest\lowspec-status.txt
set HARVESTA_PREGIG=1
echo  Part 1 of 2: four decks, 8 minutes...
start "" /wait C:\HvTest\bin\harvesta.exe --soak 8 --four-decks
echo %date% %time% part 1 done >> C:\HvTest\lowspec-status.txt
set HARVESTA_PREGIG=
set HARVESTA_SOAK_STEMS=1
echo  Part 2 of 2: four decks while stems are made, 6 minutes...
start "" /wait C:\HvTest\bin\harvesta.exe --soak 6 --four-decks
echo %date% %time% done >> C:\HvTest\lowspec-status.txt
