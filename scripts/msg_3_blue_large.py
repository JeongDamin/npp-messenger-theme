# -*- coding: utf-8 -*-
"""Notepad++ 단축키 연결용 미니 스크립트: ((( 내용 ))) 큰 파랑+밑줄 감싸기/해제 [권장: 왼쪽 Ctrl+Alt+3]"""
import os
import sys
_d = os.path.dirname(os.path.abspath(__file__)) if "__file__" in globals() else os.getcwd()
if _d not in sys.path:
    sys.path.insert(0, _d)
import messenger_theme
messenger_theme.wrap_blue_large()
